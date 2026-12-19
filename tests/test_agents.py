"""Run after cargo build --release. All writes go to a throwaway repository."""
from pathlib import Path
import os
import subprocess as sp
import tempfile
import time
import unittest

BIN = Path(__file__).resolve().parents[1] / 'target/release/bough'


class Agents(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.cwd = self.root / 'repo'
        self.cwd.mkdir()
        self.env = dict(os.environ, DEVNAP_HOME=str(self.root / 'home'))
        def git(*args):
            sp.run(['git', *args], cwd=self.cwd, check=True)
        git('init', '-q')
        (self.cwd / 'file').write_text('original')
        git('add', 'file')
        git('-c', 'user.name=devnap', '-c', 'user.email=devnap@localhost', 'commit', '-qm', 'base')

    def agent(self, name, *options):
        command = [BIN, 'agent', name, *options, '--', '/bin/sh', '-c',
                   'echo "$DEVNAP_AGENT" > file; echo "$PORT $PWD"; read -r x']
        proc = sp.Popen(command, cwd=self.cwd, env=self.env, text=True,
                        stdin=sp.PIPE, stdout=sp.PIPE)
        self.addCleanup(self.finish, proc)
        return proc

    def finish(self, proc):
        if proc.poll() is None:
            proc.stdin.write('stop\n')
            proc.stdin.flush()
        proc.wait(timeout=20)
        proc.stdin.close()
        proc.stdout.close()

    def test_parallel(self):
        for phase in ['new', 'resume']:
            start = time.monotonic()
            a, b = self.agent('one'), self.agent('two')
            port1, tree1 = a.stdout.readline().strip().split(' ', 1)
            port2, tree2 = b.stdout.readline().strip().split(' ', 1)
            elapsed = 1000 * (time.monotonic() - start)
            rss = sp.check_output(['ps', '-o', 'rss=', '-p', f'{a.pid},{b.pid}'], text=True)
            print(phase, round(elapsed, 1), 'ms for both, KiB RSS', rss.split(), flush=True)
            self.assertNotEqual(port1, port2)
            self.assertEqual((Path(tree1)/'file').read_text().strip(), 'one')
            self.assertEqual((Path(tree2)/'file').read_text().strip(), 'two')
            self.assertEqual((self.cwd/'file').read_text(), 'original')
            for name in ('one', '../bad'):
                self.assertNotEqual(self.agent(name).wait(timeout=5), 0)
            self.finish(a)
            self.finish(b)
            self.assertEqual((a.returncode, b.returncode), (0, 0))

    def test_real_databases(self):
        import shutil
        for tool in ['redis-cli','redis-server','psql','initdb','postgres']:
            if not shutil.which(tool):
                self.skipTest('missing ' + tool)
        script = r'''
set -eu
export REDISCLI_AUTH="${REDIS_URL#redis://default:}"
export REDISCLI_AUTH="${REDISCLI_AUTH%%@*}"
port="${REDIS_URL##*:}"
redis() { redis-cli -p "${port%/*}" "$@"; }
pg() { psql -XAtq "$DATABASE_URL" -v ON_ERROR_STOP=1 -c "$1"; }
echo ready
read -r x
if [ "$x" = write ]; then
    redis SET agent "$DEVNAP_AGENT" >/dev/null
    pg "CREATE TABLE sample AS SELECT '$DEVNAP_AGENT'::text AS name"
fi
echo "$(redis GET agent) $(pg 'SELECT name FROM sample')"
read -r x
echo "$(redis GET agent) $(pg 'SELECT name FROM sample')"
read -r x
'''
        def children(proc):
            ps = sp.check_output(['ps','-axo','ppid=,rss=,comm='],text=True)
            return [(Path(cmd).name,int(rss)) for ppid,rss,cmd in
                    (row.split(None,2) for row in ps.splitlines() if len(row.split(None,2))==3)
                    if ppid==str(proc.pid)]
        def memory(procs):
            rows = [tuple(map(int, line.split())) for line in
                    sp.check_output(['ps','-axo','pid=,ppid=,rss='], text=True).splitlines()]
            pids = {p.pid for p in procs}
            while True:
                added = {pid for pid, parent, _ in rows if parent in pids} - pids
                if not added:
                    break
                pids.update(added)
            print('Launcher, test shells and descendants, summed KiB RSS',
                  sum(rss for pid,_,rss in rows if pid in pids))
        def send(proc, msg):
            proc.stdin.write(msg+'\n')
            proc.stdin.flush()
        for phase in ['write', 'resume']:
            start = time.monotonic()
            agents = []
            for name in ('alpha','beta'):
                proc = sp.Popen([BIN,'agent',name,'--redis','--postgres','--idle','1','--','/bin/sh','-c',script],
                                env=self.env, cwd=self.cwd, stdin=sp.PIPE, stdout=sp.PIPE, text=True)
                self.addCleanup(self.finish,proc)
                agents.append(proc)
            for proc in agents:
                self.assertEqual(proc.stdout.readline(), 'ready\n')
                self.assertEqual(len(children(proc)),1)
            print(phase,'2 agents ready in',round(1000*(time.monotonic()-start)), 'ms')
            start=time.monotonic()
            for proc in agents:
                send(proc,phase)
            for name,proc in zip(('alpha','beta'), agents):
                self.assertEqual(proc.stdout.readline().strip(), name+' '+name)
            print('Two pairs of databases wake + queries',round(1000*(time.monotonic()-start)), 'ms')
            for proc in agents:
                print('Direct children (KiB)', children(proc))
                self.assertEqual(len(children(proc)),3)
            memory(agents)
            time.sleep(2)
            memory(agents)
            for proc in agents:
                self.assertEqual(len(children(proc)),1)
                send(proc,'wake')
            for name,proc in zip(('alpha','beta'),agents):
                self.assertEqual(proc.stdout.readline().strip(), name+' '+name)
                self.finish(proc)
                self.assertEqual(proc.returncode,0)
            print('Total disk KiB',sp.check_output(['du','-sk',self.root/'home'],text=True).split()[0])

    def test_no_implicit_vm_or_version_fallback(self):
        import json
        fake = self.root / 'colima'
        fake.write_text('#!/bin/sh\ntouch "$DEVNAP_HOME/unexpected-vm"\nexit 1\n')
        fake.chmod(0o700)
        env = dict(self.env, BOUGH_VM='off', PATH=str(self.root)+':'+self.env['PATH'])
        (self.cwd/'compose.yaml').write_text('services:\n  db: {image: postgres:99}\n  custom: {image: redis:7, command: ["special"]}\n')
        plan=json.loads(sp.check_output([BIN,'plan'],cwd=self.cwd,env=env))
        self.assertIn('postgresql',plan['missing'])
        self.assertEqual(plan['manual'],['custom'])
        self.assertFalse(plan['vmRequested'])
        for args in [('exec','--','true'), ('vm','start')]:
            self.assertNotEqual(sp.run([BIN,*args],cwd=self.cwd,env=env).returncode,0)
        self.assertFalse((self.root/'home/unexpected-vm').exists())
        self.assertFalse(list(self.root.rglob('PG_VERSION')))

    def test_dirty_resume_and_failed_launch(self):
        proc=self.agent('dirty')
        path=Path(proc.stdout.readline().split(' ',1)[1].strip())
        self.finish(proc)
        (path/'untracked').write_text('still here')
        failed=sp.run([BIN,'agent','dirty','--','/nonexistent/bough-test'],cwd=self.cwd,env=self.env)
        self.assertNotEqual(failed.returncode,0)
        self.assertEqual((path/'file').read_text(),'dirty\n')
        self.assertEqual((path/'untracked').read_text(),'still here')
        self.assertEqual(sp.run([BIN,'agent','dirty','--','true'],cwd=self.cwd,env=self.env).returncode,0)

    def test_transaction_pool_and_keep_awake(self):
        import shutil
        if not all(shutil.which(t) for t in ['postgres','initdb','psql','redis-cli','redis-server']):
            self.skipTest('native tools missing')
        sql = r'''
psql -XAtq "$DATABASE_URL" -v ON_ERROR_STOP=1 <<'SQL'
BEGIN;
CREATE TEMP TABLE held AS SELECT 42 AS answer;
SELECT pg_sleep(2);
\! sleep 2
SELECT answer FROM held;
COMMIT;
SQL
'''
        redis = r'''
set -eu
export REDISCLI_AUTH="${REDIS_URL#redis://default:}"
export REDISCLI_AUTH="${REDISCLI_AUTH%%@*}"
port="${REDIS_URL##*:}"
first=$(redis-cli -p "${port%/*}" INFO server | grep '^run_id:')
sleep 3
second=$(redis-cli -p "${port%/*}" INFO server | grep '^run_id:')
test -n "$first" && test "$first" = "$second"
'''
        result=sp.check_output([BIN,'exec','--postgres','--idle','1','--','/bin/sh','-ec',
                                sql],cwd=self.cwd,env=self.env,text=True,timeout=30)
        self.assertEqual(result.strip(),'42')
        sp.run([BIN,'exec','--redis','--keep-awake','--idle','1','--','/bin/sh','-c',
                redis],cwd=self.cwd,env=self.env,check=True,timeout=30)

    def test_redis_failure_recovery(self):
        import shutil
        if not all(shutil.which(t) for t in ['redis-cli','redis-server']):
            self.skipTest('Redis missing')
        script=r'''
set -eu
export REDISCLI_AUTH="${REDIS_URL#redis://default:}"
export REDISCLI_AUTH="${REDISCLI_AUTH%%@*}"
port="${REDIS_URL##*:}"
redis() { redis-cli -p "${port%/*}" "$@"; }
test "$(redis SET marker original)" = OK
redis SHUTDOWN
test "$(redis GET marker)" = original
'''
        sp.run([BIN,'exec','--redis','--','/bin/sh','-c',script],cwd=self.cwd,env=self.env,
               check=True,timeout=30)

    def test_native_backup_restore_rollback(self):
        """Rehearse with disposable data only. Never import user volumes."""
        import shutil
        if not all(shutil.which(t) for t in ['pg_dump','pg_restore','postgres','psql','redis-cli','redis-server']):
            self.skipTest('native backup tools missing')
        env=dict(self.env, FIXTURE=str(self.root / 'backup'))
        (self.root/'backup').mkdir(mode=0o700)
        def run(name, body):
            helpers=r'''
set -eu
export REDISCLI_AUTH="${REDIS_URL#redis://default:}"
export REDISCLI_AUTH="${REDISCLI_AUTH%%@*}"
port="${REDIS_URL##*:}"
redis() { redis-cli -p "${port%/*}" "$@"; }
pg() { psql -XAtq "$DATABASE_URL" -v ON_ERROR_STOP=1 -c "$1"; }
'''
            sp.run([BIN,'exec','--name',name,'--redis','--postgres','--','/bin/sh','-c',
                    helpers+body],env=env,cwd=self.cwd,check=True,timeout=50)
        run('original',r'''
pg "CREATE TABLE proof AS SELECT 42 AS value"
test "$(redis SET proof 42)" = OK
pg_dump -Fc "$DATABASE_URL" -f "$FIXTURE/data.dump"
redis --raw DUMP proof > "$FIXTURE/redis.dump"
''')
        raw=self.root/'backup/redis.dump'
        self.assertTrue(raw.read_bytes().endswith(b'\n'))
        raw.write_bytes(raw.read_bytes()[:-1])
        check=r'''
test "$(pg 'SELECT value FROM proof')" = 42
test "$(redis GET proof)" = 42
'''
        run('candidate',r'''
pg_restore --exit-on-error --single-transaction -d "$DATABASE_URL" "$FIXTURE/data.dump"
test "$(redis -x RESTORE proof 0 < "$FIXTURE/redis.dump")" = OK
'''+check+r'''
pg 'UPDATE proof SET value = 43'
test "$(redis SET proof 43)" = OK
''')
        # Roll back by selecting the untouched original session.
        run('original',check)

    def test_vm_arguments(self):
        fake = self.root / 'colima'
        fake.write_text('#!/bin/sh\nprintf "%s\\n" "$@"\n')
        fake.chmod(0o700)
        env = dict(self.env, BOUGH_VM='on-demand', HOME=str(self.root), PATH=str(self.root)+':'+self.env['PATH'])
        def check(*args):
            return sp.check_output([BIN,*args],text=True,env=env,cwd=self.cwd).splitlines()
        self.assertEqual(check('vm','start')[:5],['start','--profile','devnap','--runtime','containerd'])
        for profile, expected in [('eco','1'),('balanced','1.5'),('standard','2')]:
            args=check('vm','start',profile)
            self.assertEqual(args[args.index('--memory')+1],expected)
        self.assertEqual(check('build','-f','My Dockerfile','.'),
                         ['nerdctl','--profile','devnap','--','build','-f','My Dockerfile','.'])
        compose = check('agent','app','--',BIN,'compose','up')
        self.assertEqual(compose[4:6], ['compose','--project-name'])
        self.assertRegex(compose[6],r'^devnap-[0-9a-f]{12}-app$')
        self.assertIn('stopped',check('list')[0])

    def test_cli_sessions(self):
        import shutil
        bins = ['codex', 'claude']
        if not all(shutil.which(tool) for tool in bins):
            self.skipTest("both agent CLIs required")
        commands = [sp.Popen([BIN, 'agent', tool, '--', tool, '--version'],
                              env=self.env, cwd=self.cwd, stdout=sp.PIPE, text=True)
                    for tool in bins]
        for proc in commands:
            version, _ = proc.communicate(timeout=20)
            self.assertEqual(proc.returncode,0)
            self.assertTrue(version.strip())
            print(version.strip())

    def test_automatic_exec(self):
        import json
        (self.cwd/'compose.yaml').write_text('services:\n  db: {image: postgres:17}\n  cache: {image: redis:7}\n  worker: {build: .}\n')
        def run(*args):
            return sp.check_output([BIN,*args],cwd=self.cwd,env=self.env,text=True).strip()
        plan=json.loads(run('plan'))
        self.assertEqual(plan['services'],['postgresql','redis'])
        self.assertEqual(plan['manual'],['worker'])
        if plan['missing']:
            self.skipTest('missing native tools')
        self.assertEqual(run('exec','--','sh','-c','test -n "$DATABASE_URL" && test -n "$REDIS_URL" && echo "$DEVNAP_SERVICES"'),'postgresql,redis')
        self.assertFalse(list(self.root.rglob('PG_VERSION')))
        (self.cwd/'.devnap.json').write_text('{"services":["redis"]}')
        self.assertEqual(run('exec','--','sh','-c','echo "$DEVNAP_SERVICES"'),'redis')
