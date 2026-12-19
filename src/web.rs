#[cfg(windows)]
use crate::windows::{App, random};
#[cfg(unix)]
use crate::{dashboard::App, database::random};
use anyhow::{Context, Result, ensure};
use serde_json::json;
#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

static STOP: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
extern "C" fn quit(_: i32) {
    STOP.store(true, Relaxed);
}

struct Server {
    app: Mutex<App>,
    scanner: crate::storage::Scanner,
    host: String,
    token: String,
}

fn reply(sock: &mut TcpStream, code: &str, mime: &str, data: &str) -> Result<()> {
    write!(
        sock,
        "HTTP/1.1 {code}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        data.len()
    )?;
    sock.write_all(data.as_bytes())?;
    Ok(())
}
impl Server {
    fn handle(&self, mut sock: TcpStream) -> Result<()> {
        // macOS can inherit nonblocking mode from the listening socket.
        sock.set_nonblocking(false)?;
        sock.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut buf = vec![0u8; 65536];
        let mut n = 0;
        let (offset, len) = loop {
            let read = sock.read(&mut buf[n..])?;
            ensure!(read > 0, "Incomplete request");
            n += read;
            let mut headers = [httparse::EMPTY_HEADER; 32];
            let mut req = httparse::Request::new(&mut headers);
            let httparse::Status::Complete(offset) = req.parse(&buf[..n])? else {
                continue;
            };
            let header = |key: &str| {
                req.headers
                    .iter()
                    .find(|h| h.name.eq_ignore_ascii_case(key))
                    .and_then(|h| std::str::from_utf8(h.value).ok())
                    .unwrap_or_default()
            };
            if header("host") != self.host {
                return reply(&mut sock, "403 Forbidden", "text/plain", "Invalid host");
            }
            if req.method == Some("GET") {
                let (mime, body) = match req.path {
                    Some("/") => {
                        return reply(
                            &mut sock,
                            "200 OK",
                            "text/html",
                            &include_str!("../ui/index.html").replace("__TOKEN__", &self.token),
                        );
                    }
                    Some("/bough.svg" | "/favicon.ico") => {
                        ("image/svg+xml", include_str!("../ui/bough.svg"))
                    }
                    Some("/tools.js") => ("text/javascript", include_str!("../ui/tools.js")),
                    Some("/docs.js") => ("text/javascript", include_str!("../ui/docs.js")),
                    Some("/usage.js") => ("text/javascript", include_str!("../ui/usage.js")),
                    Some("/app.js") => ("text/javascript", include_str!("../ui/app.js")),
                    Some("/style.css") => ("text/css", include_str!("../ui/style.css")),
                    Some("/icons.json") => ("application/json", include_str!("../ui/icons.json")),
                    _ => return reply(&mut sock, "404 Not Found", "text/plain", "Not found"),
                };
                return reply(&mut sock, "200 OK", mime, body);
            }
            if req.method != Some("POST")
                || req.path != Some("/api")
                || header("x-devnap") != self.token
                || header("origin") != format!("http://{}", self.host)
            {
                return reply(&mut sock, "403 Forbidden", "text/plain", "Invalid request");
            }
            let len = header("content-length").parse::<usize>()?;
            ensure!(len <= buf.len() - offset, "Request too large");
            break (offset, len);
        };
        if n < offset + len {
            sock.read_exact(&mut buf[n..offset + len])?;
        }
        let body: serde_json::Value = serde_json::from_slice(&buf[offset..offset + len])?;
        if body["op"] == "quit" {
            STOP.store(true, Relaxed);
            return reply(&mut sock, "200 OK", "application/json", "{}");
        }
        let result = if matches!(body["op"].as_str(), Some("disk_scan" | "disk_trash")) {
            self.scanner.request(&body)
        } else {
            workload(&self.app, &body)
        };
        match result {
            Ok(v) => reply(&mut sock, "200 OK", "application/json", &v.to_string()),
            Err(e) => reply(
                &mut sock,
                "400 Bad Request",
                "application/json",
                &json!({"error":format!("{e:#}")}).to_string(),
            ),
        }
    }
}

#[cfg(unix)]
fn workload(app: &Mutex<App>, body: &serde_json::Value) -> Result<serde_json::Value> {
    match body["op"].as_str() {
        // Keep the read-only VM query outside the dashboard lock so the
        // local snapshot can render while the Linux runtime responds.
        Some("image_status") => crate::workspace::home()
            .and_then(|root| crate::images::list(&root.join("dashboard/images")))
            .map(serde_json::Value::Array),
        Some("doctor") => crate::metrics::doctor(),
        Some("agent_stats") => crate::metrics::agent_stats(),
        Some("stats") => {
            let services = app.lock().unwrap().service_pids();
            crate::metrics::stats(&services)
        }
        _ => app.lock().unwrap().request(body),
    }
}

#[cfg(unix)]
pub fn bridge() -> Result<i32> {
    let app = Mutex::new(App::new()?);
    for line in std::io::stdin().lines() {
        let body = serde_json::from_str(&line?)?;
        let result = match workload(&app, &body) {
            Ok(data) => json!({"data":data}),
            Err(e) => json!({"error":format!("{e:#}")}),
        };
        println!("{result}");
    }
    Ok(0)
}

#[cfg(windows)]
fn workload(app: &Mutex<App>, body: &serde_json::Value) -> Result<serde_json::Value> {
    app.lock().unwrap().request(body)
}

fn open_url(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = Command::new("xdg-open");
    #[cfg(windows)]
    let mut cmd = Command::new("explorer.exe");
    cmd.arg(url).spawn()?;
    Ok(())
}

pub fn serve(args: Vec<String>) -> Result<i32> {
    let mut port = 7411u16;
    let mut open = true;
    for arg in args {
        if arg == "--no-open" {
            open = false;
        } else {
            port = arg.parse().context("usage: bough ui [PORT] [--no-open]")?
        }
    }
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(e) if open && e.kind() == std::io::ErrorKind::AddrInUse => {
            let mut stream = TcpStream::connect(("127.0.0.1", port))?;
            stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            write!(
                stream,
                "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            )?;
            let mut html = String::new();
            stream.take(8192).read_to_string(&mut html)?;
            ensure!(
                html.contains("<meta name=\"devnap\""),
                "Dashboard port busy"
            );
            open_url(&format!("http://127.0.0.1:{port}/"))?;
            return Ok(0);
        }
        Err(e) => return Err(e.into()),
    };
    let host = listener.local_addr()?.to_string();
    let server = Arc::new(Server {
        app: Mutex::new(App::new()?),
        scanner: Default::default(),
        host: host.clone(),
        token: random()?,
    });
    #[cfg(unix)]
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        unsafe {
            libc::signal(sig, quit as *const () as libc::sighandler_t);
        }
    }
    let url = format!("http://{host}/");
    println!("Bough {url}");
    if open {
        let _ = open_url(&url);
    }
    listener.set_nonblocking(true)?;
    #[cfg(unix)]
    let mut ready = libc::pollfd {
        fd: listener.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    while !STOP.load(Relaxed) {
        #[cfg(unix)]
        {
            // Wake immediately on a connection. The timeout bounds shutdown latency.
            // SAFETY: ready is a single initialized pollfd and listener remains alive.
            if unsafe { libc::poll(&mut ready, 1, 250) } < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err.into());
            }
            if ready.revents == 0 {
                continue;
            }
        }
        #[cfg(windows)]
        let accepted = match listener.accept() {
            Ok(pair) => Ok::<_, std::io::Error>(pair),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        #[cfg(unix)]
        let accepted = listener.accept();
        if let Ok((sock, _)) = accepted
            && Arc::strong_count(&server) < 32
        {
            let server = server.clone();
            thread::spawn(move || {
                let _ = server.handle(sock);
            });
        }
    }
    while Arc::strong_count(&server) > 1 {
        thread::sleep(Duration::from_millis(40));
    }
    Ok(0)
}
