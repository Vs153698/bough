"""Optional end-to-end test uses a disposable Grove on the development VM."""

import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import unittest
import uuid

BIN = Path(__file__).resolve().parents[1] / "target/release/bough"


class Grove(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name)
        self.file = self.path / "grove.yaml"
        self.name = "check-" + uuid.uuid4().hex[:12]
        self.call("init")
        self.file.write_text(
            "name: " + self.name + "\n" + self.file.read_text().split("\n", 1)[1]
        )

    def call(self, *args, success=True):
        result = subprocess.run(
            [BIN, *args],
            cwd=self.path,
            text=True,
            capture_output=True,
            env=dict(os.environ, DEVNAP_HOME=str(self.path / "state")),
            timeout=100,
        )
        self.assertEqual(result.returncode == 0, success, result.stderr)
        return result.stdout

    def test_check(self):
        old = self.file.read_text()
        self.call("init", success=False)
        self.assertEqual(old, self.file.read_text())
        self.assertIn("create  cache", self.call("check"))
        self.assertIn("grove.yaml", self.call("plan"))
        self.file.write_text(old + '    environment: {LOCAL: "${VALUE}"}\n')
        self.call("check", success=False)
        (self.path / ".env").write_text("VALUE=example-only\n")
        self.assertNotIn("example-only", self.call("check"))
        for invalid in [
            old.replace("6381:6379", '6381:6379", "6381:6380'),
            old.replace("cache:/data", "/tmp:/data"),
            old + "    privileged: true\n",
        ]:
            self.file.write_text(invalid)
            self.call("check", success=False)

    @unittest.skipUnless(os.getenv("DEVNAP_TEST_COLIMA"), "opt-in Colima test")
    def test_up(self):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        self.file.write_text(self.file.read_text().replace("6381:6379", f"{port}:6379"))

        def redis(cmd):
            for _ in range(40):
                try:
                    with socket.create_connection(("127.0.0.1", port), 1) as s:
                        s.sendall(cmd + b"\r\n")
                        data = s.recv(128)
                        if data and not data.startswith(b"-LOADING "):
                            return data
                except OSError:
                    pass
                time.sleep(0.1)
            self.fail("Redis did not respond")

        try:
            self.assertIn("create  cache", self.call("up"))
            self.assertIn(b"OK", redis(b"SET grove-test preserved"))
            self.assertIn("running  cache", self.call("up"))
            self.call("grove", self.name, "stop")
            self.assertIn("start  cache", self.call("up"))
            self.assertIn(b"preserved", redis(b"GET grove-test"))
            self.file.write_text(self.file.read_text().replace("7-alpine", "6-alpine"))
            self.call("up", success=False)
        finally:
            for f in (self.path / "state/dashboard/images").glob("*.json"):
                item = json.loads(f.read_text())
                if item["nest"] == self.name:
                    self.call("ctl", "rm", "-f", item["container"])
                    self.call("ctl", "volume", "rm", self.name + "_cache")
                    self.call("ctl", "network", "rm", "devnap-" + self.name)
