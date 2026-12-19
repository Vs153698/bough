//! Per-session database config. Servers accept only private Unix socket traffic.
use crate::workspace::mkdir;
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

pub fn random() -> Result<String> {
    let mut bytes = [0u8; 24];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|x| format!("{x:02x}")).collect())
}

pub fn private_write(path: &Path, text: &str) -> Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(text.as_bytes())?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Redis,
    Postgres,
}

pub struct Database {
    pub kind: Kind,
    pub dir: PathBuf,
    pub socket: PathBuf,
    pub child: Option<Child>,
    binary: PathBuf,
}

impl Database {
    pub fn prepare(
        kind: Kind,
        base: &Path,
        port: u16,
        agent: &mut Command,
        major: Option<u16>,
    ) -> Result<Self> {
        let redis = kind == Kind::Redis;
        let name = if redis { "redis" } else { "postgres" };
        let dir = base.join(name);
        let version = dir.join("data/PG_VERSION");
        let major = if !redis && version.try_exists()? {
            let old = fs::read_to_string(&version)?.trim().parse::<u16>()?;
            ensure!(
                major.is_none_or(|m| m == old),
                "PostgreSQL version conflict. Existing data was left alone"
            );
            Some(old)
        } else {
            major
        };
        let binary=crate::plan::database_bin(if redis{"redis"}else{"postgresql"},major)
            .with_context(||format!("No compatible native {name} for requested version {major:?}. No VM or installation started"))?
            .canonicalize()?;
        mkdir(&dir)?;
        let key = dir.join("password");
        if !key.exists() {
            private_write(&key, &random()?)?;
        }
        let password = fs::read_to_string(&key)?;
        ensure!(
            password.len() == 48 && password.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid password file"
        );
        let address = format!("127.0.0.1:{port}");
        if redis {
            agent.env(
                "REDIS_URL",
                format!("redis://default:{password}@{address}/0"),
            );
            let config = dir.join("redis.conf");
            if !config.exists() {
                private_write(
                    &config,
                    &format!(
                        "port 0\nrequirepass {password}\nappendonly yes\nsave \"\"\nmaxmemory 64mb\nmaxmemory-policy noeviction\n"
                    ),
                )?;
            }
        } else {
            agent.env(
                "DATABASE_URL",
                format!("postgresql://devnap:{password}@{address}/postgres"),
            );
        }
        // macOS limits Unix socket paths to 104 bytes.
        let tmp = Path::new("/tmp").join(format!("devnap-{}", random()?));
        fs::DirBuilder::new().mode(0o700).create(&tmp)?;
        let socket = tmp.join(if redis { "redis.sock" } else { ".s.PGSQL.5432" });
        Ok(Self {
            kind,
            dir,
            socket,
            child: None,
            binary,
        })
    }

    pub fn start(&mut self) -> Result<bool> {
        if let Some(child) = &mut self.child
            && child.try_wait()?.is_none()
        {
            return Ok(false);
        }
        if self.kind == Kind::Postgres && !self.dir.join("data/PG_VERSION").exists() {
            let status = Command::new(self.binary.with_file_name("initdb"))
                .current_dir(&self.dir)
                .args([
                    "-D",
                    "data",
                    "-U",
                    "devnap",
                    "--pwfile=password",
                    "--auth=scram-sha-256",
                    "--no-locale",
                    "-E",
                    "UTF8",
                ])
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .status()
                .context("install PostgreSQL and put initdb on PATH")?;
            ensure!(status.success(), "initdb failed in {}", self.dir.display());
        }
        let mut cmd = if self.kind == Kind::Redis {
            let mut cmd = Command::new(&self.binary);
            cmd.args(["redis.conf", "--aof-load-truncated", "no", "--unixsocket"])
                .arg(&self.socket);
            cmd
        } else {
            let mut cmd = Command::new(&self.binary);
            cmd.args([
                "-D", "data", "-h", "", "-p", "5432", "-B", "2048", "-N", "20", "-k",
            ])
            .arg(self.socket.parent().unwrap());
            cmd
        };
        let log = File::create(self.dir.join("latest.log"))?;
        self.child = Some(
            cmd.current_dir(&self.dir)
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()
                .context("start database. Check your PATH")?,
        );
        Ok(true)
    }

    // Sleep is opt-in for private, unscheduled databases. A missing client
    // tool, failed probe, background worker or persistence error vetoes it.
    pub fn safe_to_sleep(&self) -> bool {
        self.probe().unwrap_or(false)
    }
    fn probe(&self) -> Result<bool> {
        let pass = fs::read_to_string(self.dir.join("password"))?;
        if self.kind == Kind::Postgres {
            let mut cmd = Command::new(self.binary.with_file_name("psql"));
            cmd.env_clear().env("PGPASSWORD",pass).env("PGCONNECT_TIMEOUT","1")
               .env("PGOPTIONS","-c statement_timeout=800")
               .args(["-XAtqw","-h"]).arg(self.socket.parent().unwrap())
               .args(["-p","5432","-U","devnap","-d","postgres","-c",
               "SELECT current_setting('shared_preload_libraries') = '' AND NOT EXISTS (SELECT FROM pg_prepared_xacts) AND NOT EXISTS (SELECT FROM pg_replication_slots) AND NOT EXISTS (SELECT FROM pg_subscription) AND NOT EXISTS (SELECT FROM pg_stat_activity WHERE pid <> pg_backend_pid() AND backend_type NOT IN ('checkpointer','background writer','walwriter','autovacuum launcher','logical replication launcher','archiver'))"]);
            return Ok(crate::images::output(&mut cmd)? == "t");
        }
        let cli = self.binary.with_file_name("redis-cli");
        let query = |args: &[&str]| {
            crate::images::output(
                Command::new(&cli)
                    .env_clear()
                    .env("REDISCLI_AUTH", &pass)
                    .args(["--raw", "-s"])
                    .arg(&self.socket)
                    .args(args),
            )
        };
        let info = query(&["INFO", "all"])?;
        Ok(redis_idle(&info) && query(&["MODULE", "LIST"])?.is_empty())
    }
    pub fn stop(&mut self, idle: bool) {
        if let Some(mut child) = self.child.take() {
            if matches!(child.try_wait(), Ok(None)) {
                let sig = if idle || self.kind == Kind::Redis {
                    libc::SIGTERM
                } else {
                    libc::SIGINT
                };
                // The child is still ours and unreaped. PostgreSQL SIGINT requests fast shutdown.
                unsafe {
                    libc::kill(child.id() as i32, sig);
                }
            }
            let _ = child.wait();
        }
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        self.stop(false);
        let _ = fs::remove_dir(self.socket.parent().unwrap());
    }
}

fn redis_idle(info: &str) -> bool {
    let fields: std::collections::HashMap<_, _> =
        info.lines().filter_map(|l| l.split_once(':')).collect();
    [
        ("connected_clients", "1"),
        ("blocked_clients", "0"),
        ("connected_slaves", "0"),
        ("role", "master"),
        ("loading", "0"),
        ("aof_enabled", "1"),
        ("aof_last_write_status", "ok"),
        ("aof_rewrite_in_progress", "0"),
        ("aof_rewrite_scheduled", "0"),
        ("rdb_bgsave_in_progress", "0"),
        ("module_fork_in_progress", "0"),
        ("lazyfree_pending_objects", "0"),
    ]
    .iter()
    .all(|(k, v)| fields.get(k) == Some(v))
}

#[test]
fn unknown_redis_state_is_busy() {
    assert!(!redis_idle("connected_clients:1\naof_enabled:1"));
}
