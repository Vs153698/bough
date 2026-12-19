//! Only manage containers created by this instance. Never mount host paths.
use crate::{database::random, native::find};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

pub fn engine(name: &str) -> Result<Command> {
    match name {
        "colima" => Ok(crate::linux::engine()),
        "docker" => {
            let mut c = Command::new(find("docker").context("Docker CLI missing")?);
            c.args(["--context", "desktop-linux"]);
            Ok(c)
        }
        _ => bail!("Choose a runtime"),
    }
}
// A stalled desktop engine must not tie up the whole dashboard indefinitely.
fn timed(c: &mut Command) -> Result<std::process::Output> {
    use std::{
        io::Read,
        process::Stdio,
        thread,
        time::{Duration, Instant},
    };
    let max = if c.get_program().as_encoded_bytes().ends_with(b"/redis-cli")
        || c.get_program().as_encoded_bytes().ends_with(b"/psql")
    {
        2
    } else if c.get_args().any(|a| a == "create" || a == "install") {
        600
    } else if c.get_program() == "/usr/bin/ssh"
        || c.get_args()
            .any(|a| a == "ps" || a == "stats" || a == "status")
    {
        5
    } else {
        20
    };
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    fn read(mut pipe: impl Read) -> std::io::Result<Vec<u8>> {
        let mut data = vec![];
        let mut buf = [0u8; 8192];
        loop {
            let n = pipe.read(&mut buf)?;
            if n == 0 {
                return Ok(data);
            }
            if data.len() > 1024 * 1024 {
                data.drain(..524288);
            }
            data.extend_from_slice(&buf[..n]);
        }
    }
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let out = thread::spawn(move || read(stdout));
    let err = thread::spawn(move || read(stderr));
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(std::process::Output {
                status,
                stdout: out.join().unwrap()?,
                stderr: err.join().unwrap()?,
            });
        }
        if start.elapsed() > Duration::from_secs(max) {
            let _ = child.kill();
            let _ = child.wait();
            bail!(
                "{} timed out after {max}s. Check the runtime, then refresh My services before retrying.",
                c.get_program().to_string_lossy()
            );
        }
        thread::sleep(Duration::from_millis(20));
    }
}
pub fn output(c: &mut Command) -> Result<String> {
    let out = timed(c)?;
    let errors = String::from_utf8_lossy(&out.stderr);
    ensure!(
        out.status.success(),
        "{}",
        if errors.is_empty() {
            format!("Command failed ({})", out.status)
        } else {
            errors
                .chars()
                .rev()
                .take(1500)
                .collect::<String>()
                .chars()
                .rev()
                .collect()
        }
    );
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}
pub fn text<'a>(body: &'a Value, key: &str) -> Result<&'a str> {
    body[key].as_str().with_context(|| format!("Missing {key}"))
}
pub(crate) fn slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 50
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}
pub fn port(n: &Value) -> Result<u16> {
    n.as_u64()
        .and_then(|v| u16::try_from(v).ok())
        .filter(|v| *v > 0)
        .context("Port must be between 1 and 65535")
}

pub(crate) fn create_args(b: &Value, uid: &str) -> Result<Vec<String>> {
    let image = text(b, "image")?;
    ensure!(
        image.len() <= 255
            && image.starts_with(|c: char| c.is_ascii_alphanumeric())
            && image
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"./_-:@".contains(&c)),
        "Invalid image name"
    );
    let memory = b["memory"].as_u64().context("Set a memory limit")?;
    ensure!((32..=8192).contains(&memory), "Use 32 to 8192 MiB");
    let mut args = vec![
        "create".into(),
        "--name".into(),
        format!("devnap-{uid}"),
        "--label".into(),
        "devnap.ui=1".into(),
        "--cpus".into(),
        crate::budget::cpu(b)?,
        "--memory".into(),
        format!("{memory}m"),
    ];
    if !b["internal"].is_null() || !b["host"].is_null() {
        let host = port(&b["host"])?;
        let inner = port(&b["internal"])?;
        args.extend(["-p".into(), format!("127.0.0.1:{host}:{inner}")]);
    }
    if let Some(path) = b["volume"].as_str().filter(|s| !s.is_empty()) {
        ensure!(
            path.starts_with('/')
                && path.len() < 180
                && path
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/_.-".contains(&c)),
            "Use an absolute container data directory"
        );
        args.extend(["-v".into(), format!("devnap-{uid}:{path}")]);
    }
    let env = b["env"].as_str().unwrap_or_default();
    if b["eco"] == true {
        for &(key, val) in crate::budget::defaults(image) {
            if !env
                .lines()
                .any(|l| l.split_once('=').is_some_and(|(k, _)| k == key))
            {
                args.extend(["-e".into(), format!("{key}={val}")]);
            }
        }
    }
    for line in env.lines().filter(|s| !s.is_empty()) {
        let (key, _) = line
            .split_once('=')
            .context("Enter one KEY=value per line")?;
        ensure!(slug(key), "Invalid environment variable name");
        args.extend(["-e".into(), line.into()]);
    }
    args.push(image.into());
    if let Some(extra) = b["args"].as_str() {
        args.extend(extra.lines().filter(|s| !s.is_empty()).map(str::to_owned));
    }
    Ok(args)
}

pub fn create(root: &Path, b: &Value) -> Result<()> {
    create_with(root, b, &[], None)
}

pub(crate) fn create_with(
    root: &Path,
    b: &Value,
    flags: &[String],
    volume: Option<&str>,
) -> Result<()> {
    let name = text(b, "name")?;
    ensure!(
        slug(name),
        "Use letters, digits, underscores or dashes for the name"
    );
    let runtime = text(b, "engine")?;
    let uid = random()?[..16].to_string();
    let mut cmd = engine(runtime)?;
    let nest = b["nest"].as_str().unwrap_or("default");
    ensure!(
        slug(nest) && nest.starts_with(|ch: char| ch.is_ascii_alphanumeric()),
        "Use a short app name with letters, digits, underscores or dashes"
    );
    let existing = records(root)?;
    ensure!(
        !existing
            .iter()
            .any(|v| v["engine"] == runtime && v["nest"] == nest && v["name"] == name),
        "A service with this name already exists in the Grove"
    );
    let mut args = create_args(b, &uid)?;
    args.splice(1..1, flags.iter().cloned());
    if runtime == "colima" {
        let network = if existing
            .iter()
            .any(|v| v["nest"] == nest && v["protected"] == true)
        {
            nest.to_owned()
        } else {
            format!("devnap-{nest}")
        };
        if output(engine(runtime)?.args(["network", "inspect", &network])).is_err() {
            output(engine(runtime)?.args(["network", "create", &network]))?;
        }
        args.splice(
            1..1,
            [
                "--network".to_owned(),
                network,
                "--label".into(),
                format!("devnap.nest={nest}"),
            ],
        );
    }
    cmd.args(args);
    let file = root.join(format!("{uid}.json"));
    let mut item = json!({"id":uid,"nest":nest,"name":name,"engine":runtime,"image":b["image"],"host":b["host"],"internal":b["internal"],"memory":b["memory"],"cpus":crate::budget::cpu(b)?,"eco":b["eco"],"volume":b["volume"]});
    if !flags.is_empty() {
        item["ports"] = b["ports"].clone();
        item["host"] = b["ports"][0].clone();
        item["volume"] = json!(volume);
    }
    let id = output(&mut cmd)?;
    let id = id
        .lines()
        .last()
        .context("Runtime did not return a container ID")?;
    ensure!(
        id.len() >= 12 && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "Runtime returned an unexpected ID"
    );
    item["container"] = json!(id);
    fs::write(&file, item.to_string())?;
    if b["start"] == false {
        return Ok(());
    }
    output(engine(runtime)?.args(["start", id]))
        .context("Created, but failed to start. See My services")?;
    Ok(())
}

pub fn records(root: &Path) -> Result<Vec<Value>> {
    if !root.exists() {
        return Ok(vec![]);
    }
    let mut items = vec![];
    for entry in fs::read_dir(root)? {
        let p = entry?.path();
        if p.extension().is_some_and(|e| e == "json") {
            let mut item: Value = serde_json::from_slice(&fs::read(p)?)?;
            item["state"] = json!("Offline");
            items.push(item);
        }
    }
    Ok(items)
}
pub fn list(root: &Path) -> Result<Vec<Value>> {
    let mut items = records(root)?;
    for runtime in ["docker", "colima"] {
        if !items.iter().any(|i| i["engine"] == runtime) {
            continue;
        }
        if cfg!(target_os = "macos") && runtime == "colima" && !crate::linux::socket_present() {
            continue;
        }
        let quick = if runtime == "colima" {
            crate::linux::guest(
                "sudo -n nerdctl ps -a --filter label=devnap.ui=1 --format '{{.ID}} {{.Status}}'",
            )
            .and_then(|mut c| output(&mut c).ok())
        } else {
            None
        };
        let Ok(lines) = quick.map(Ok).unwrap_or_else(|| {
            engine(runtime).and_then(|mut c| {
                output(c.args([
                    "ps",
                    "-a",
                    "--filter",
                    "label=devnap.ui=1",
                    "--format",
                    "{{.ID}} {{.Status}}",
                ]))
            })
        }) else {
            continue;
        };
        for item in items.iter_mut().filter(|v| v["engine"] == runtime) {
            let id = text(item, "container")?;
            let status = lines.lines().find_map(|line| {
                let (short, status) = line.split_once(' ')?;
                (short.len() >= 12 && id.starts_with(short)).then_some(status)
            });
            item["state"] = json!(match status {
                Some(s) if s.to_lowercase().contains("paused") => "Sleeping",
                Some(s)
                    if s.to_lowercase().starts_with("up") || s.eq_ignore_ascii_case("running") =>
                    "Running",
                Some(_) => "Stopped",
                None => "Missing",
            });
        }
    }

    Ok(items)
}
pub fn action(root: &Path, b: &Value, action: &str) -> Result<String> {
    let uid = text(b, "id")?;
    ensure!(slug(uid), "Bad service ID");
    let path = root.join(format!("{uid}.json"));
    let item: Value = serde_json::from_slice(&fs::read(&path)?)?;
    let mut cmd = engine(text(&item, "engine")?)?;
    let id = text(&item, "container")?;
    ensure!(
        id.len() >= 12 && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid ID"
    );
    match action {
        "wake" => {
            crate::sleep::resume(id)?;
            Ok("Awake".into())
        }

        "start" | "stop" => {
            if action == "stop" && item["engine"] == "colima" {
                crate::sleep::resume(id)?;
            }
            let status = output(cmd.args([action, id]))?;

            Ok(status)
        }
        "logs" => {
            let out = timed(cmd.args(["logs", "--tail", "300", id]))?;
            Ok(format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ))
        }
        "remove" => {
            ensure!(
                item["protected"] != true,
                "This migrated service is protected"
            );
            output(cmd.args(["rm", id]))?;
            fs::remove_file(path)?;
            Ok("Removed".into())
        }
        _ => bail!("Unsupported image action"),
    }
}

pub fn nest(root: &Path, name: &str, verb: &str) -> Result<String> {
    ensure!(matches!(verb, "start" | "stop"), "Use start or stop");
    let items = list(root)?;
    for item in &items {
        if item["nest"] == name && item["engine"] == "colima" && item["state"] == "Sleeping" {
            crate::sleep::resume(text(item, "container")?)?;
        }
    }
    let ids: Vec<_> = items
        .iter()
        .filter(|v| v["nest"] == name && v["engine"] == "colima")
        .filter(|v| {
            if verb == "stop" {
                v["state"] != "Stopped"
            } else {
                v["state"] == "Stopped"
            }
        })
        .filter_map(|v| v["container"].as_str())
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .collect();
    if ids.is_empty() {
        ensure!(
            items.iter().any(|v| v["nest"] == name
                && matches!(
                    v["state"].as_str(),
                    Some("Running" | "Stopped" | "Sleeping")
                )),
            "No available services in this Grove"
        );
        return Ok("Grove already in requested state".into());
    }
    let mut cmd = engine("colima")?;
    cmd.arg(verb).args(&ids);
    let message = output(&mut cmd)?;

    Ok(message)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budget() {
        let mut b = json!({"image":"grafana/grafana:latest","memory":224,"cpus":0.5,"eco":true,"env":"GOMAXPROCS=2"});
        let args = create_args(&b, "sample").unwrap();
        assert!(args.contains(&"0.5".to_owned()));
        assert!(args.contains(&"GOMEMLIMIT=144MiB".to_owned()));
        assert!(!args.contains(&"GOMAXPROCS=1".to_owned()));
        b["cpus"] = json!(0);
        assert!(create_args(&b, "sample").is_err());
    }
    #[test]
    fn validate() {
        let mut v =
            json!({"image":"my.registry:5000/x/y:v3","host":8123,"internal":80,"memory":128});
        assert!(
            create_args(&v, "a")
                .unwrap()
                .contains(&"127.0.0.1:8123:80".to_string())
        );
        v["volume"] = json!("/host:/other");
        assert!(create_args(&v, "a").is_err());
        v["volume"] = Value::Null;
        v["image"] = json!("--privileged");
        assert!(create_args(&v, "a").is_err());
    }
}
