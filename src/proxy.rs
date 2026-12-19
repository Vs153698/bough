use crate::database::{Database, Kind};
use anyhow::{Result, bail};
use std::{
    io,
    net::{Shutdown, TcpListener, TcpStream},
    os::{fd::AsRawFd, unix::net::UnixStream},
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub struct Proxy(
    Arc<AtomicBool>,
    Option<JoinHandle<()>>,
    TcpListener,
    Arc<AtomicU32>,
);

impl Proxy {
    pub fn pid(&self) -> u32 {
        self.3.load(Relaxed)
    }
    pub fn bind(
        kind: Kind,
        base: &Path,
        cmd: &mut Command,
        idle: Duration,
        port: u16,
        major: Option<u16>,
    ) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        listener.set_nonblocking(true)?;
        let mut db = Database::prepare(kind, base, listener.local_addr()?.port(), cmd, major)?;
        let wake = listener.try_clone()?;
        let done = Arc::new(AtomicBool::new(false));
        let stop = done.clone();
        let pid = Arc::new(AtomicU32::new(0));
        let status = pid.clone();
        let handle = thread::spawn(move || {
            let clients = Arc::new(());
            let mut last = Instant::now();
            let mut poll = libc::pollfd {
                fd: listener.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            while !stop.load(Relaxed) {
                // A final connection wakes a sleeping poll.
                let timeout = if db.child.is_none() || idle.is_zero() {
                    -1
                } else {
                    250
                };
                unsafe {
                    libc::poll(&mut poll, 1, timeout);
                }
                if stop.load(Relaxed) {
                    break;
                }
                if let Ok((stream, _)) = listener.accept() {
                    if let Err(e) = connect(stream, &mut db, clients.clone(), &stop) {
                        eprintln!("bough: {e:#}. See {}/latest.log", db.dir.display());
                    }
                    status.store(db.child.as_ref().map_or(0, |c| c.id()), Relaxed);
                    last = Instant::now();
                } else if Arc::strong_count(&clients) > 1 {
                    last = Instant::now();
                } else if !idle.is_zero() && last.elapsed() >= idle {
                    last = Instant::now();
                    if !db.safe_to_sleep() {
                        continue;
                    }
                    // A client may have arrived while the server was being probed.
                    if unsafe { libc::poll(&mut poll, 1, 0) } != 0 {
                        continue;
                    }
                    db.stop(true);
                    status.store(0, Relaxed);
                }
            }
        });
        Ok(Self(done, Some(handle), wake, pid))
    }
}
impl Drop for Proxy {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
        // A loopback connection is portable across macOS and Linux listeners.
        if let Ok(addr) = self.2.local_addr() {
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(50));
        }
        let _ = self.1.take().unwrap().join();
    }
}

fn connect(
    mut client: TcpStream,
    db: &mut Database,
    active: Arc<()>,
    stop: &AtomicBool,
) -> Result<()> {
    let cold = db.start()?;
    if db.kind == Kind::Postgres {
        // A socket exists during recovery before PostgreSQL accepts queries.
        let deadline = Instant::now() + Duration::from_secs(30);
        while !std::fs::read_to_string(db.dir.join("data/postmaster.pid")).is_ok_and(|pid| {
            pid.lines()
                .last()
                .is_some_and(|line| line.trim() == "ready")
        }) {
            if stop.load(Relaxed) {
                return Ok(());
            }
            if db.child.as_mut().unwrap().try_wait()?.is_some() || Instant::now() > deadline {
                bail!("PostgreSQL failed to become ready");
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    let start = Instant::now();
    let mut server = loop {
        if stop.load(Relaxed) {
            return Ok(());
        }
        if db.child.as_mut().unwrap().try_wait()?.is_some() {
            bail!("database exited")
        }
        match UnixStream::connect(&db.socket) {
            Ok(mut sock) => {
                // A Redis socket opens before its append-only log has replayed.
                if cold && db.kind == Kind::Redis {
                    use std::io::{BufRead, Write};
                    let pass = std::fs::read_to_string(db.dir.join("password"))?;
                    anyhow::ensure!(
                        pass.len() == 48 && pass.bytes().all(|b| b.is_ascii_hexdigit()),
                        "Invalid Redis credential"
                    );
                    sock.set_read_timeout(Some(Duration::from_secs(2)))?;
                    write!(sock, "AUTH {pass}\r\nPING\r\n")?;
                    let mut reader = io::BufReader::new(sock);
                    let mut reply = String::new();
                    reader.read_line(&mut reply)?;
                    reader.read_line(&mut reply)?;
                    if reply != "+OK\r\n+PONG\r\n" {
                        if reply.contains("-LOADING") && start.elapsed() < Duration::from_secs(20) {
                            thread::sleep(Duration::from_millis(15));
                            continue;
                        }
                        bail!("Redis failed its readiness check")
                    }
                    // Never hand the authenticated probe connection to a client.
                    break UnixStream::connect(&db.socket)?;
                }
                break sock;
            }
            Err(_) if start.elapsed() < Duration::from_secs(15) => {
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) => return Err(e.into()),
        }
    };
    client.set_nonblocking(false)?;
    client.set_nodelay(true)?;
    let mut input = client.try_clone()?;
    let mut output = server.try_clone()?;
    let hold = active.clone();
    thread::Builder::new().spawn(move || {
        let _guard = hold;
        let _ = io::copy(&mut input, &mut output);
        let _ = output.shutdown(Shutdown::Write);
    })?;
    thread::Builder::new().spawn(move || {
        let _guard = active;
        let _ = io::copy(&mut server, &mut client);
        let _ = client.shutdown(Shutdown::Both);
    })?;
    Ok(())
}
