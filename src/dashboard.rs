use crate::{
    database::random,
    images::{self, output, text},
    native::{self, Native},
    workspace,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    env,
    fs::{self, File},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

pub struct App {
    root: PathBuf,
    images: PathBuf,
    running: HashMap<String, Native>,

    _lock: File,
}

pub fn disk(p: &Path) -> Result<Value> {
    let df = output(Command::new("df").arg("-k").arg(p))?;
    let mut fields = df
        .lines()
        .last()
        .context("Missing disk information")?
        .split_whitespace();
    let total = fields.nth(1).unwrap_or("0").parse::<u64>()?;
    let free = fields.nth(1).unwrap_or("0").parse::<u64>()?;
    Ok(json!({"total":total,"free":free}))
}

fn agents() -> Result<Vec<Value>> {
    let mut all = vec![];
    let root = workspace::home()?;
    for base in [root.clone(), root.join("local")] {
        if !base.is_dir() {
            continue;
        }
        for project in fs::read_dir(&base)? {
            let path = project?.path();
            if path.file_name().unwrap().len() != 12 || !path.is_dir() {
                continue;
            }
            for agent in fs::read_dir(path)? {
                let dir = agent?.path();
                if !dir.join("work/.git").is_file() && !dir.join("session.json").exists() {
                    continue;
                }
                let lock = File::open(dir.join("active"))?;
                let active = lock.try_lock().is_err();
                let mut item=fs::read(dir.join("session.json")).ok().and_then(|v|serde_json::from_slice::<Value>(&v).ok()).unwrap_or_else(||json!({"name":dir.file_name().unwrap().to_string_lossy(),"path":dir.join("work")}));
                item["running"] = json!(active);
                item["pid"] = json!(
                    fs::read_to_string(dir.join("owner"))
                        .ok()
                        .and_then(|s| s.parse::<u32>().ok())
                );
                if item["local"] != true || active {
                    all.push(item);
                }
            }
        }
    }
    Ok(all)
}

fn launch(root: &Path, b: &Value) -> Result<()> {
    let repo = Path::new(text(b, "repo")?).canonicalize()?;
    ensure!(
        repo.is_absolute() && repo.is_dir(),
        "Choose a project folder"
    );
    let name = text(b, "name")?;
    ensure!(
        name.len() <= 40
            && name.starts_with(|c: char| c.is_ascii_lowercase())
            && name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_".contains(&c)),
        "Use a lowercase name like api-fix"
    );
    let cli = text(b, "cli")?;
    ensure!(
        matches!(cli, "codex" | "claude" | "shell"),
        "Unsupported agent"
    );
    output(
        Command::new("git")
            .current_dir(&repo)
            .args(["rev-parse", "--verify", "HEAD"]),
    )
    .context("Choose a Git repository with a commit")?;
    if cfg!(target_os = "linux") {
        let mut terminal = Command::new("x-terminal-emulator");
        terminal
            .current_dir(&repo)
            .arg("-e")
            .arg(env::current_exe()?)
            .args(["agent", name])
            .arg(if b["auto"] == true {
                "--auto"
            } else {
                "--manual"
            });
        for id in ["redis", "postgres", "grafana", "prometheus"] {
            if b[id] == true {
                terminal.arg(format!("--{id}"));
            }
        }
        if cli != "shell" {
            terminal.args(["--", cli]);
        }
        terminal
            .spawn()
            .context("Open an agent from your terminal or install x-terminal-emulator")?;
        return Ok(());
    }
    let quote = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "'\"'\"'"));
    let mut script = format!(
        "#!/bin/sh\nset -e\nrm -f -- \"$0\"\ncd {}\nexport DEVNAP_HOME={}\nexec {} agent {name}",
        quote(&repo),
        quote(&workspace::home()?),
        quote(&env::current_exe()?)
    );
    script.push_str(if b["auto"] == true {
        " --auto"
    } else {
        " --manual"
    });
    for service in ["redis", "postgres", "grafana", "prometheus"] {
        if b[service] == true {
            script.push_str(&format!(" --{service}"));
        }
    }
    if cli != "shell" {
        script.push_str(&format!(" -- {cli}"));
    }
    let cmd = root.join(format!("{}.command", random()?));
    crate::database::private_write(&cmd, &script)?;
    fs::set_permissions(&cmd, fs::Permissions::from_mode(0o700))?;
    output(
        Command::new("/usr/bin/open")
            .args(["-a", "Terminal"])
            .arg(cmd),
    )?;
    Ok(())
}

impl App {
    pub fn new() -> Result<Self> {
        let root = workspace::home()?.join("dashboard");
        let images = root.join("images");
        workspace::mkdir(&images)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("active"))?;
        lock.try_lock().context("Dashboard already active")?;
        fs::write(root.join("owner"), std::process::id().to_string())?;
        Ok(Self {
            root,
            images,
            running: HashMap::new(),
            _lock: lock,
        })
    }
    fn state(&mut self, live: bool) -> Result<Value> {
        self.running.retain(|_, s| s.alive());
        let mut items = vec![];
        for (id, formula, bin, port) in native::ITEMS {
            let binary = native::find(bin);
            let installed_name = binary
                .as_ref()
                .and_then(|path| path.canonicalize().ok())
                .and_then(|p| {
                    p.parent()?
                        .parent()?
                        .parent()?
                        .file_name()?
                        .to_str()
                        .map(str::to_owned)
                })
                .filter(|f| f.starts_with(id));
            let mut item = json!({"id":id,"formula":installed_name.as_deref().unwrap_or(formula),"installed":binary.is_some(),"port":port,"state":"Stopped"});
            if let Some(service) = self.running.get(id) {
                item.as_object_mut()
                    .unwrap()
                    .extend(service.detail().as_object().unwrap().clone());
            }
            items.push(item);
        }
        let images = if live {
            images::list(&self.images)?
        } else {
            images::records(&self.images)?
        };
        Ok(json!({"native":items,"images":images,"agents":agents()?,
            "disk":disk(&self.root)?,"cwd":env::current_dir()?,"os":env::consts::OS,"arch":env::consts::ARCH,
            "docker":native::find("docker").is_some(),"colima":native::find(crate::linux::tool()).is_some(),
            "brew":native::find("brew").is_some()}))
    }
    pub fn service_pids(&mut self) -> Vec<(String, u32)> {
        self.running.retain(|_, s| s.alive());
        self.running
            .iter()
            .map(|(id, s)| (id.clone(), s.pid()))
            .collect()
    }
    pub fn request(&mut self, b: &Value) -> Result<Value> {
        let op = text(b, "op")?;
        match op {
            "state" => return self.state(b["live"] != false),
            "grove_check" | "grove_up" => {
                let path = Path::new(text(b, "path")?);
                ensure!(path.is_absolute(), "Enter the absolute path to grove.yaml");
                return Ok(json!({"message":crate::grove::apply(path,op=="grove_check")?}));
            }
            "nest" => {
                return Ok(
                    json!({"message":images::nest(&self.images,text(b,"name")?,text(b,"action")?)?}),
                );
            }
            "agent" => launch(&self.root, b)?,
            "autosleep" | "timer" => {
                bail!("Linux services stay awake. Use an explicit stop after checking for jobs.")
            }
            "create" => {
                images::create(&self.images, b)?;
            }
            "vm" => {
                let action = text(b, "action")?;
                ensure!(
                    matches!(action, "start" | "stop" | "status"),
                    "Unknown action"
                );
                let mut vm = Command::new(env::current_exe()?);
                vm.args(["vm", action]);
                if action == "start"
                    && let Some(profile) = b["profile"].as_str().filter(|p| !p.is_empty())
                {
                    vm.arg(profile);
                }
                let out = vm.output()?;
                let msg = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                ensure!(out.status.success(), "{msg}");
                return Ok(json!({"message":msg}));
            }
            "install-vm" => {
                output(
                    Command::new("brew")
                        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
                        .env("HOMEBREW_NO_INSTALL_CLEANUP", "1")
                        .args(["install", "colima"]),
                )?;
            }
            _ => {
                let id = text(b, "id")?;
                if !native::ITEMS.iter().any(|v| v.0 == id) {
                    return Ok(json!({"message":images::action(&self.images,b,op)?}));
                }
                match op {
                    "install" => native::install(id)?,
                    "start" => {
                        ensure!(!self.running.contains_key(id), "Already running");
                        let idle = if matches!(id, "redis" | "postgresql")
                            && b["idleOptIn"] == true
                            && b["always"] != true
                        {
                            300
                        } else {
                            0
                        };
                        let service = Native::start(
                            &self.root,
                            id,
                            images::port(&b["port"])?,
                            std::time::Duration::from_secs(idle),
                        )?;
                        self.running.insert(id.to_string(), service);
                    }
                    "stop" => {
                        self.running.remove(id);
                    }
                    "credential" if id == "grafana" => {
                        return Ok(
                            json!({"message":fs::read_to_string(self.root.join("grafana/password"))?}),
                        );
                    }
                    "logs" => {
                        let name = if id == "postgresql" { "postgres" } else { id };
                        let path = self.root.join(name).join("latest.log");
                        let msg = if path.exists() {
                            output(Command::new("tail").args(["-n", "300"]).arg(path))?
                        } else {
                            "No log yet. Connect to wake the service.".into()
                        };
                        return Ok(json!({"message":msg}));
                    }
                    _ => bail!("Unknown action"),
                }
            }
        }
        Ok(json!({}))
    }
}
