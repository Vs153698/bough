//! One copy of each native dashboard service, separate from agent databases.
use crate::{
    database::{self, Kind},
    proxy::Proxy,
    workspace::mkdir,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

pub const ITEMS: [(&str, &str, &str, u16); 4] = [
    ("grafana", "grafana", "grafana", 3000),
    ("prometheus", "prometheus", "prometheus", 9090),
    ("redis", "redis", "redis-server", 6379),
    ("postgresql", "postgresql@17", "postgres", 5432),
];

pub fn find(binary: &str) -> Option<PathBuf> {
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .collect();
    for root in ["/opt/homebrew", "/usr/local"] {
        dirs.push(Path::new(root).join("bin"));
        dirs.push(Path::new(root).join("opt/postgresql@17/bin"));
    }
    dirs.into_iter()
        .map(|d| d.join(binary))
        .find(|p| p.is_file())
}

pub fn install(id: &str) -> Result<()> {
    let (_, formula, bin, _) = ITEMS
        .iter()
        .find(|i| i.0 == id)
        .context("Unknown native service")?;
    ensure!(find(bin).is_none(), "Already installed");
    let out = Command::new(find("brew").context("Homebrew is required")?)
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_NO_INSTALL_CLEANUP", "1")
        .args(["install", "--formula", formula])
        .output()?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    ensure!(
        find(bin).is_some(),
        "Installation finished but {bin} is missing from PATH"
    );
    Ok(())
}

pub struct Native {
    pub port: u16,
    pub url: String,
    child: Option<Child>,
    _proxy: Option<Proxy>,

    idle: Duration,
}
impl Native {
    pub fn pid(&self) -> u32 {
        self.child
            .as_ref()
            .map(Child::id)
            .or_else(|| self._proxy.as_ref().map(Proxy::pid))
            .unwrap_or_default()
    }
    pub fn alive(&mut self) -> bool {
        if let Some(p) = &mut self.child
            && !matches!(p.try_wait(), Ok(None))
        {
            return false;
        }
        true
    }
    pub fn detail(&self) -> Value {
        let state = if self._proxy.is_some() && self.pid() == 0 {
            "Listening"
        } else {
            "Running"
        };
        json!({"port":self.port,"url":self.url,"idleSeconds":self.idle.as_secs(),"state":state})
    }
    pub fn start(base: &Path, id: &str, port: u16, idle: Duration) -> Result<Self> {
        let (_, _, bin, _) = ITEMS
            .iter()
            .find(|i| i.0 == id)
            .context("Unknown service")?;
        let program = find(bin).context("Install this service first")?;
        let dir = base.join(id);
        mkdir(&dir)?;
        let mut cmd = Command::new(program.clone());
        if matches!(id, "grafana" | "prometheus") {
            cmd.env("GOMAXPROCS", "1");
        }
        let mut me = Self {
            port,
            url: format!("http://127.0.0.1:{port}"),
            child: None,
            _proxy: None,

            idle,
        };
        if id == "redis" || id == "postgresql" {
            let kind = if id == "redis" {
                Kind::Redis
            } else {
                Kind::Postgres
            };
            me._proxy = Some(Proxy::bind(kind, base, &mut cmd, idle, port, None)?);
            me.url = cmd
                .get_envs()
                .next()
                .unwrap()
                .1
                .unwrap()
                .to_string_lossy()
                .into_owned();
            return Ok(me);
        }
        let listener = std::net::TcpListener::bind(("127.0.0.1", port))
            .context("Port in use. Pick another port")?;
        let public = port;
        drop(listener);
        match id {
            "prometheus" => {
                let cfg = dir.join("prometheus.yml");
                // A user-supplied config takes priority over the generated self-scrape.
                let config = if cfg.exists() {
                    "prometheus.yml"
                } else {
                    fs::write(
                        dir.join("self.yml"),
                        format!(
                            "global:\n  scrape_interval: 30s\nscrape_configs:\n  - job_name: devnap\n    static_configs:\n      - targets: ['127.0.0.1:{port}']\n"
                        ),
                    )?;
                    "self.yml"
                };
                cmd.arg(format!("--web.external-url=http://127.0.0.1:{public}"))
                    .arg(format!("--config.file={config}"))
                    .args([
                        "--storage.tsdb.path=data",
                        "--storage.tsdb.retention.time=24h",
                        "--storage.tsdb.retention.size=256MB",
                        "--query.max-concurrency=4",
                    ])
                    .arg(format!("--web.listen-address=127.0.0.1:{port}"));
            }
            "grafana" => {
                let root = program
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("share/grafana");
                ensure!(
                    root.join("conf/defaults.ini").exists(),
                    "Grafana assets not found at {}",
                    root.display()
                );
                for sub in ["data", "logs", "plugins", "provisioning/datasources"] {
                    mkdir(&dir.join(sub))?;
                }
                cmd.arg("server")
                    .arg("--homepath")
                    .arg(root)
                    .env("GF_SERVER_HTTP_ADDR", "127.0.0.1")
                    .env("GF_SERVER_HTTP_PORT", port.to_string())
                    .env("GF_SERVER_ROOT_URL", format!("http://127.0.0.1:{public}/"))
                    .env("GF_PATHS_DATA", dir.join("data"))
                    .env("GF_PATHS_LOGS", dir.join("logs"))
                    .env("GF_PATHS_PLUGINS", dir.join("plugins"))
                    .env("GF_PATHS_PROVISIONING", dir.join("provisioning"))
                    .env("GF_ANALYTICS_REPORTING_ENABLED", "false")
                    .env("GF_ANALYTICS_CHECK_FOR_UPDATES", "false")
                    .env("GF_ANALYTICS_CHECK_FOR_PLUGIN_UPDATES", "false")
                    .env("GF_PLUGINS_PREINSTALL_DISABLED", "true");
                let password = dir.join("password");
                if !password.exists() {
                    database::private_write(&password, &database::random()?)?;
                }
                cmd.env("GF_SECURITY_ADMIN_PASSWORD", fs::read_to_string(password)?);
            }
            _ => bail!("Unsupported native program"),
        }
        let log = File::create(dir.join("latest.log"))?;
        me.child = Some(
            cmd.current_dir(&dir)
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()?,
        );
        std::thread::sleep(Duration::from_millis(250));
        ensure!(
            me.alive(),
            "Service exited. See {}",
            dir.join("latest.log").display()
        );
        Ok(me)
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        if let Some(p) = &mut self.child
            && matches!(p.try_wait(), Ok(None))
        {
            unsafe {
                libc::kill(p.id() as i32, libc::SIGTERM);
            }
            let _ = p.wait();
        }
    }
}
