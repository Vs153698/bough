"""Mac, native only. Compare a previous Bough binary to the build in target/release.
Use a fresh temporary repo per trial. Synthetic workers, no model calls or network.
"""
import argparse
import json
import os
from pathlib import Path
import selectors
import subprocess as sp
import tempfile
import time

CURRENT = Path(__file__).resolve().parents[1] / 'target/release/bough'
WORK = r'''
set -eu
export REDISCLI_AUTH="${REDIS_URL#redis://default:}"
export REDISCLI_AUTH="${REDISCLI_AUTH%%@*}"
port="${REDIS_URL##*:}"
echo "$DEVNAP_AGENT" > tracked
while read -r msg; do
    attempts=0
    while :; do
        reply=$(redis-cli -p "${port%/*}" SET owner "$DEVNAP_AGENT")
        case "$reply" in
            OK) break ;;
            *LOADING*) echo "Redis loading, retry" >&2; attempts=$((attempts+1)); test "$attempts" -lt 20; sleep 0.05 ;;
            *) echo "SET failed" >&2; exit 2 ;;
        esac
    done
    test "$(redis-cli -p "${port%/*}" GET owner)" = "$DEVNAP_AGENT"
    if [ "$DEVNAP_AGENT" = api ]; then
        test "$(psql -XAtq "$DATABASE_URL" -v ON_ERROR_STOP=1 -c 'BEGIN' -c 'SELECT sum(i) FROM generate_series(1,10000) i' -c 'COMMIT')" = 50005000
    fi
    git diff --quiet -- tracked && exit 3
    echo ok
done
'''

def trial(binary, label, n):
    with tempfile.TemporaryDirectory(prefix="bough-trial-") as tmp:
        root = Path(tmp).resolve()
        repo = root / "project"
        repo.mkdir()
        env = dict(os.environ, DEVNAP_HOME=str(root / "state"), BOUGH_VM="off",
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
        # Fail closed even for older binaries that predate BOUGH_VM.
        sentinel = root / "colima"
        sentinel.write_text('#!/bin/sh\ntouch "$DEVNAP_HOME/vm-attempt"; exit 98\n')
        sentinel.chmod(0o700)
        env["PATH"] = str(root) + ":" + env["PATH"]
        def call(*args):
            return sp.check_output(args, cwd=repo, text=True, env=env)
        def spawn(*args):
            return sp.Popen([binary,*args], cwd=repo, text=True, env=env,
                            stdin=sp.PIPE, stdout=sp.PIPE)
        def snapshot():
            result = json.loads(call(CURRENT, "stats"))
            h = result["host"]
            if h["vmState"] != "off" or not h["complete"] or h["system"] is None:
                raise RuntimeError("Need a complete native-only snapshot")
            return h
        call("git","init","-q")
        (repo / "tracked").write_text("base")
        call("git","add","tracked")
        call("git","-c","user.name=Trial","-c","user.email=test@localhost","commit","-qm","base")
        before = snapshot()
        srv = spawn("ui","0","--no-open")
        agents = []
        try:
            assert srv.stdout.readline().startswith("Bough ")
            # Instrument only the test home for older dashboards without an owner file.
            (root / "state/dashboard/owner").write_text(str(srv.pid))
            dashboard = snapshot()
            assert dashboard["dashboardTreeMiB"] > 0
            start = time.monotonic()
            for name, flags in [("api",["--postgres","--redis"]), ("worker",["--redis"])]:
                agents.append(spawn("agent",name,*flags,"--idle","3","--","/bin/sh","-c",WORK))
            def request():
                with selectors.DefaultSelector() as selector:
                    for proc in agents:
                        selector.register(proc.stdout, selectors.EVENT_READ)
                        proc.stdin.write("work\n")
                        proc.stdin.flush()
                    while selector.get_map():
                        ready = selector.select(40)
                        if not ready:
                            raise TimeoutError("worker timed out")
                        for event,_ in ready:
                            if event.fileobj.readline() != "ok\n":
                                raise RuntimeError("worker failed")
                            selector.unregister(event.fileobj)
            request()
            cold = (time.monotonic()-start)*1000
            active = snapshot()
            warm = []
            for _ in range(5):
                start = time.monotonic()
                request()
                warm.append(round((time.monotonic()-start)*1000,1))
            hot = snapshot()
            time.sleep(5)
            idle = snapshot()
            start = time.monotonic()
            request()
            wake = (time.monotonic()-start)*1000
            assert active["agentTreesMiB"] > 0 and hot["pidCount"] > idle["pidCount"]
            assert not (root/"state/vm-attempt").exists()
            assert (repo/"tracked").read_text() == "base"
            print(json.dumps(dict(build=label,trial=n,coldMs=round(cold,1),warmMs=warm,
                wakeMs=round(wake,1),before=before,dashboard=dashboard,active=active,
                hot=hot,idle=idle)),flush=True)
        finally:
            for proc in agents:
                proc.stdin.close()
            for proc in agents:
                proc.wait(timeout=30)
            srv.terminate()
            srv.wait(timeout=10)

if __name__ == "__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--previous",type=Path)
    parser.add_argument("--trials",type=int,default=3)
    args=parser.parse_args()
    builds=[(CURRENT,"current")]
    if args.previous:
        builds.insert(0,(args.previous.resolve(),"previous"))
    for n in range(args.trials):
        for exe,label in (builds if n%2==0 else builds[::-1]):
            trial(exe,label,n+1)
