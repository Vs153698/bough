"""Real dashboard requests. Set DEVNAP_TEST_DOCKER=1 for a cached Mailpit image."""

import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time
import unittest
import urllib.request
import urllib.error

BIN = Path(__file__).resolve().parents[1] / "target/release/bough"


class Dashboard(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        srv = subprocess.Popen(
            [BIN, "ui", "0", "--no-open"],
            stdout=subprocess.PIPE,
            text=True,
            env=dict(os.environ, DEVNAP_HOME=tmp.name),
        )

        def shutdown():
            srv.terminate()
            srv.wait(timeout=15)
            srv.stdout.close()

        self.addCleanup(shutdown)
        self.url = srv.stdout.readline().split()[1].rstrip("/")
        html = urllib.request.urlopen(self.url, timeout=5).read().decode()
        self.token = re.search(r'name="devnap" content="([a-f0-9]+)"', html)[1]

    def test_legacy_idle_and_timer_are_inert(self):
        record = self.home / "dashboard/images/legacy.json"
        record.write_text(json.dumps(dict(id="legacy", engine="colima",
            container="f"*64, host=55001, idleSeconds=5)))
        original = record.read_bytes()
        for op in ("timer", "autosleep"):
            with self.assertRaisesRegex(AssertionError,"stay awake"):
                self.api(op, id="legacy", seconds=60, minutes=1)
        self.assertEqual(record.read_bytes(),original)

    def test_host_accounting(self):
        import sys
        if sys.platform != "darwin":
            self.skipTest("Mac footprint")
        host = self.api("stats")["host"]
        self.assertGreater(host["dashboardTreeMiB"],0)
        if host["vmState"]=="off":
            self.assertTrue(host["complete"],host)
            self.assertEqual(host["pidCount"],1)
            self.assertEqual(host["vmMiB"],0)
        if host["complete"]:
            self.assertAlmostEqual(host["attributedMiB"], sum(host[k] for k in
                ["nativeMiB","agentTreesMiB","dashboardTreeMiB","vmMiB"]))
        else:
            self.assertIsNone(host["attributedMiB"])

    def test_local_snapshot(self):
        record = self.home / "dashboard/images/example.json"
        record.write_text(json.dumps({"id": "example", "engine": "colima"}))
        metadata = self.api("state", live=False)["images"][0]
        self.assertEqual(metadata["id"], "example")
        self.assertIn("rows", self.api("agent_stats"))

    def api(self, op, **kw):
        req = urllib.request.Request(
            self.url + "/api",
            json.dumps(dict(op=op, **kw)).encode(),
            {
                "Origin": self.url,
                "X-Devnap": self.token,
                "Content-Type": "application/json",
            },
        )
        try:
            with urllib.request.urlopen(req, timeout=30) as res:
                return json.load(res)
        except urllib.error.HTTPError as e:
            if e.code == 403:
                raise
            self.fail(e.read().decode())

    def test_native(self):
        import socket

        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        state = self.api("state")
        self.assertGreater(state["disk"]["free"], 0)
        if not next(s for s in state["native"] if s["id"] == "redis")["installed"]:
            self.skipTest("Redis unavailable")
        self.api("start", id="redis", port=port)
        url = next(s for s in self.api("state")["native"] if s["id"] == "redis")["url"]
        response = subprocess.check_output(
            ["redis-cli", "--no-auth-warning", "-u", url, "ping"]
        )
        self.assertIn(b"PONG", response)
        self.api("stop", id="redis")
        self.token = "wrong"
        with self.assertRaises(urllib.error.HTTPError) as e:
            self.api("state")
        self.assertEqual(e.exception.code, 403)

    @unittest.skipUnless(os.getenv("DEVNAP_TEST_DOCKER"), "opt-in Docker test")
    def test_image(self):
        import socket

        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        subprocess.run(
            [
                "docker",
                "--context",
                "desktop-linux",
                "image",
                "inspect",
                "axllent/mailpit:latest",
            ],
            stdout=subprocess.DEVNULL,
            check=True,
        )
        self.api(
            "create",
            name="mail-test",
            image="axllent/mailpit:latest",
            engine="docker",
            memory=128,
            internal=8025,
            host=port,
            start=False,
        )
        item = self.api("state")["images"][0]
        uid = item["id"]
        try:
            self.assertEqual(item["state"], "Stopped")
            if os.getenv("DEVNAP_TEST_DOCKER") != "run":
                return
            self.api("start", id=uid)
            self.assertEqual(self.api("state")["images"][0]["state"], "Running")
            for _ in range(30):
                try:
                    with urllib.request.urlopen(
                        f"http://127.0.0.1:{port}", timeout=2
                    ) as res:
                        self.assertEqual(res.status, 200)
                    break
                except OSError:
                    time.sleep(0.2)
            else:
                self.fail("Mailpit did not start")
            self.api("logs", id=uid)
            self.api("stop", id=uid)
            self.assertEqual(self.api("state")["images"][0]["state"], "Stopped")
            self.api("start", id=uid)
        finally:
            if self.api("state")["images"][0]["state"] == "Running":
                self.api("stop", id=uid)
            self.api("remove", id=uid)
        self.assertFalse(self.api("state")["images"])

    def test_monitoring_launch_arguments(self):
        # Validate the Homebrew integration without installing anything system-wide.
        with tempfile.TemporaryDirectory() as t:
            base = Path(t)
            brew = base / "brew"
            brew.write_text("""#!/bin/sh
set -eu
[ "$1" = install ] && [ "$2" = --formula ]
mkdir -p "$TEST_HOME/opt/bin" "$TEST_HOME/opt/share/grafana/conf"
touch "$TEST_HOME/opt/share/grafana/conf/defaults.ini"
cp "$TEST_HOME/fixture" "$TEST_HOME/opt/bin/$3"
""")
            fixture = base / "fixture"
            fixture.write_text("""#!/bin/sh
echo "$@" "$GF_SERVER_HTTP_ADDR" "$GF_SERVER_HTTP_PORT"
exec /bin/sleep 30
""")
            for path in (brew, fixture):
                path.chmod(0o700)
            env = dict(
                os.environ,
                TEST_HOME=t,
                DEVNAP_HOME=t,
                PATH=t + ":" + str(base / "opt/bin") + ":/usr/bin:/bin",
            )
            with subprocess.Popen(
                [BIN, "ui", "0", "--no-open"],
                env=env,
                stdout=subprocess.PIPE,
                text=True,
            ) as srv:
                try:
                    self.url = srv.stdout.readline().split()[1].rstrip("/")
                    html = urllib.request.urlopen(self.url, timeout=5).read().decode()
                    self.token = re.search(
                        r'name="devnap" content="([a-f0-9]+)"', html
                    )[1]
                    for item in self.api("state")["native"]:
                        name = item["id"]
                        if name not in ("grafana", "prometheus") or item["installed"]:
                            continue
                        self.api("install", id=name)
                        self.api("start", id=name, port=59680, always=True)
                        log = self.api("logs", id=name)["message"]
                        for _ in range(25):
                            if log:
                                break
                            time.sleep(0.1)
                            log = self.api("logs", id=name)["message"]
                        self.assertIn("127.0.0.1", log)
                        self.assertIn("59680", log)
                        if name == "prometheus":
                            self.assertIn("retention.size=256MB", log)
                            self.assertIn(
                                "127.0.0.1:59680",
                                (base / "dashboard/prometheus/self.yml").read_text(),
                            )
                        else:
                            self.assertIn("server --homepath", log)
                            self.assertTrue(
                                (base / "dashboard/grafana/password").exists()
                            )
                        self.api("stop", id=name)
                finally:
                    srv.terminate()

    @unittest.skipUnless(os.getenv("DEVNAP_TEST_COLIMA"), "opt-in Colima test")
    def test_colima(self):
        import socket

        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        self.api(
            "create",
            name="alpine-check",
            image="busybox:1.37",
            cpus=0.5,
            eco=True,
            engine="colima",
            host=port,
            internal=8080,
            memory=64,
            args="httpd\n-f\n-p\n8080\n-h\n/etc",
        )
        item = self.api("state")["images"][0]
        uid = item["id"]
        try:
            self.assertEqual(item["state"], "Running")
            for _ in range(20):
                try:
                    with urllib.request.urlopen(
                        f"http://127.0.0.1:{port}/hostname", timeout=2
                    ) as res:
                        self.assertTrue(res.read())
                    break
                except OSError:
                    time.sleep(0.3)
            else:
                self.fail("Port forwarding failed")
            with self.assertRaisesRegex(AssertionError, "stay awake"):
                self.api("timer",id=uid,minutes=15)
            stats = self.api("stats", desktop=False)
            self.assertIn("alpine-check", [row["name"] for row in stats["rows"]], stats)
            self.assertGreater(stats["memory"], 0)
        finally:
            self.api("stop", id=uid)
            self.api("remove", id=uid)
