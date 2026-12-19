//! Project environments. Validate the entire file before changing runtime state.
use crate::{images, linux, metrics, workspace};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::Write,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grove {
    name: String,
    services: BTreeMap<String, Service>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Service {
    image: String,
    memory: u64,
    cpus: Option<f64>,
    #[serde(default)]
    eco: bool,
    #[serde(default)]
    ports: Vec<String>,
    #[serde(default)]
    command: Vec<String>,
    #[serde(default)]
    environment: BTreeMap<String, String>,
    volume: Option<String>,
    postgres_init: Option<String>,
}

fn valid(s: &str) -> bool {
    images::slug(s) && s.starts_with(|c: char| c.is_ascii_alphanumeric())
}
fn read(path: &Path) -> Result<String> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && meta.len() < 1_048_576,
        "Expected a regular file under 1 MiB"
    );
    Ok(fs::read_to_string(path)?)
}
fn resolve(value: &str, local: &str) -> Result<String> {
    let Some(key) = value.strip_prefix("${").and_then(|v| v.strip_suffix('}')) else {
        ensure!(!value.contains("${"), "Use a whole variable reference");
        return Ok(value.into());
    };
    ensure!(images::slug(key), "Invalid variable");
    // Only project-local values are available to the manifest.
    let raw = local
        .lines()
        .filter_map(|l| l.trim().split_once('='))
        .find(|(k, _)| k.trim() == key)
        .with_context(|| format!("Set {key} in the project's .env"))?
        .1
        .trim();
    let v = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(raw);
    ensure!(!v.is_empty(), "Empty {key} in .env");
    Ok(v.into())
}
struct Entry {
    body: Value,
    flags: Vec<String>,
    volume: Option<String>,
}
fn load(path: &Path) -> Result<(String, Vec<Entry>)> {
    ensure!(
        path.file_name().is_some_and(|v| v == "grove.yaml"),
        "Select a grove.yaml file"
    );
    let doc: Grove = serde_yaml_ng::from_str(&read(path)?).map_err(|e| {
        anyhow::anyhow!(
            "Invalid grove.yaml near line {}. Check field names and types.",
            e.location().map_or(1, |l| l.line())
        )
    })?;
    ensure!(
        valid(&doc.name) && !doc.services.is_empty(),
        "Use a valid Grove name and at least one service"
    );
    let dir = path
        .canonicalize()?
        .parent()
        .context("Missing project directory")?
        .to_path_buf();
    let dotenv = dir.join(".env");
    let local = if dotenv.exists() {
        read(&dotenv)?
    } else {
        String::new()
    };
    let mut all = vec![];
    let mut used = HashSet::new();
    let mut volumes = HashSet::new();
    for (name, s) in doc.services {
        ensure!(valid(&name), "Invalid service name");
        let mut flags = vec!["--restart".into(), "unless-stopped".into()];
        let mut ports = Vec::<u16>::new();
        for mapping in s.ports {
            let (host, service) = mapping
                .split_once(':')
                .context("Expected host:service ports")?;
            let (h, p) = (host.parse::<u16>()?, service.parse::<u16>()?);
            ensure!(
                h > 0 && p > 0 && used.insert(h),
                "Invalid or duplicate host port {h}"
            );
            ports.push(h);
            flags.extend(["-p".into(), format!("127.0.0.1:{h}:{p}")]);
        }
        let mut volume = None;
        if let Some(v) = s.volume {
            let (key, target) = v
                .split_once(':')
                .context("Expected volumeName:/directory")?;
            ensure!(
                valid(key)
                    && volumes.insert(key.to_string())
                    && target.starts_with('/')
                    && target.len() > 1
                    && !target.contains("..")
                    && target
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c)),
                "Use a unique named volume and an absolute service directory"
            );
            let id = format!("{}_{key}", doc.name);
            flags.extend(["-v".into(), format!("{id}:{target}")]);
            volume = Some(id);
        }
        if let Some(init) = s.postgres_init {
            let source = dir.join(init).canonicalize()?;
            ensure!(
                source.is_dir()
                    && source.starts_with(&dir)
                    && source != dir
                    && !source.to_string_lossy().contains(':'),
                "Choose a PostgreSQL init folder within the project"
            );
            flags.extend([
                "-v".into(),
                format!("{}:/docker-entrypoint-initdb.d:ro", source.display()),
            ]);
        }
        let mut env = vec![];
        for (k, v) in s.environment {
            ensure!(images::slug(&k), "Invalid environment name");
            let value = resolve(&v, &local)?;
            ensure!(
                !value.contains(['\r', '\n', '\0']),
                "Use a single line per environment variable"
            );
            env.push(format!("{k}={value}"));
        }
        ensure!(
            s.command
                .iter()
                .all(|a| !a.is_empty() && !a.contains(['\r', '\n', '\0'])),
            "Use one nonempty string per argument"
        );
        let body = json!({"name":name,"engine":"colima","nest":doc.name,"image":s.image,"memory":s.memory,"cpus":s.cpus,"eco":s.eco,"ports":ports,"env":env.join("\n"),"args":s.command.join("\n")});
        images::create_args(&body, "preview")?;
        all.push(Entry {
            body,
            flags,
            volume,
        });
    }
    Ok((doc.name, all))
}
pub fn apply(path: &Path, check: bool) -> Result<String> {
    let (name, entries) = load(path)?;
    let root = workspace::home()?.join("dashboard/images");
    workspace::mkdir(&root)?;
    let lock = File::create(root.join(".grove.lock"))?;
    lock.try_lock()
        .context("Another Grove is being configured")?;
    let mut boot = None;
    if !check && !metrics::vm_running() {
        validate_and_run(true, &name, &entries, &root)?;
        ensure!(
            std::env::var("BOUGH_VM").unwrap_or_else(|_| "on-demand".into()) == "on-demand",
            "Automatic VM startup disabled"
        );
        ensure!(
            std::env::var_os("HOME").is_some_and(|h| Path::new(&h)
                .join(".colima/_lima/colima-devnap/disk")
                .is_file()),
            "No local VM disk. Explicitly set up the runtime before using Linux images"
        );
        let t = std::time::Instant::now();
        ensure!(
            linux::run("vm", vec!["start".into()])? == 0,
            "VM startup failed"
        );
        ensure!(metrics::vm_running(), "VM unavailable after startup");
        boot = Some(t.elapsed().as_millis());
    }
    let summary = validate_and_run(check, &name, &entries, &root)?;
    let status = if check {
        "preview only".into()
    } else if let Some(ms) = boot {
        format!("started in {ms} ms")
    } else {
        "already available".into()
    };
    Ok(format!("{summary}\nLinux runtime · {status}"))
}
fn validate_and_run(check: bool, name: &str, entries: &[Entry], root: &Path) -> Result<String> {
    let existing = if check {
        images::records(root)?
    } else {
        images::list(root)?
    };
    let mut steps = vec![];
    let mut summary = vec![format!("Grove {name}")];
    for entry in entries {
        let b = &entry.body;
        let id = images::text(b, "name")?;
        let mut found = existing
            .iter()
            .filter(|v| v["engine"] == "colima" && v["nest"] == name && v["name"] == id);
        let item = found.next();
        if let Some(volume) = &entry.volume {
            ensure!(
                !existing
                    .iter()
                    .any(|v| v["volume"] == *volume && (v["nest"] != name || v["name"] != id)),
                "Volume {volume} already belongs to a different service"
            );
        }
        ensure!(found.next().is_none(), "Multiple services called {id}");
        let step =
            if let Some(v) = item {
                let mut current = v["ports"].as_array().cloned().unwrap_or_default();
                if current.is_empty() && !v["host"].is_null() {
                    current.push(v["host"].clone());
                }
                let mut requested = b["ports"].as_array().unwrap().clone();
                current.sort_by_key(Value::as_u64);
                requested.sort_by_key(Value::as_u64);
                ensure!(
                    v["image"] == b["image"]
                        && current == requested
                        && v["volume"] == json!(entry.volume),
                    "{id} differs in image, ports or storage. Refusing to replace it."
                );
                match v["state"].as_str() {
                    _ if check => "reuse",
                    Some("Running") => "running",
                    Some("Sleeping") => "wake",
                    Some("Stopped") => "start",
                    _ => bail!(
                        "{id} is unavailable. Check the runtime and saved data before retrying."
                    ),
                }
            } else {
                for p in b["ports"].as_array().unwrap() {
                    ensure!(
                        !existing.iter().any(|v| v["host"] == *p
                            || v["ports"].as_array().is_some_and(|a| a.contains(p))),
                        "Port {p} belongs to another service"
                    );
                }
                "create"
            };
        summary.push(format!(
            "{step}  {id}  {}  {}",
            images::text(b, "image")?,
            b["ports"]
        ));
        steps.push((step, item, entry));
    }
    if !check {
        for (step, item, e) in steps {
            match step {
                "start" | "wake" => {
                    images::action(root, item.unwrap(), step)?;
                }
                "create" => images::create_with(root, &e.body, &e.flags, e.volume.as_deref())?,
                _ => {}
            }
        }
    }
    Ok(summary.join("\n"))
}
pub fn init() -> Result<()> {
    let dir = std::env::current_dir()?;
    let name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| valid(s))
        .unwrap_or("my-app");
    let mut file = File::create_new("grove.yaml")
        .context("Cannot create grove.yaml without overwriting an existing file")?;
    writeln!(
        file,
        "name: {name}\nservices:\n  cache:\n    image: redis:7-alpine\n    memory: 128\n    ports: [\"6381:6379\"]\n    volume: cache:/data\n    command: [redis-server, --appendonly, 'yes']"
    )?;
    println!("Created grove.yaml. Edit services and host ports, then run bough up.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dotenv_is_local_only() {
        assert_eq!(resolve("${X}", "X='two=three'").unwrap(), "two=three");
        assert!(resolve("${HOME}", "").is_err());
        assert!(resolve("x${X}", "X=y").is_err());
    }
}
