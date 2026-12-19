//! Take a snapshot only when requested. Keep history in the active browser tab.
use crate::{
    images::{engine, output},
    native::find,
    workspace::home,
};
use anyhow::Result;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    path::Path,
    process::Command,
};

fn memory(input: &str) -> Option<f64> {
    let pos = input
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(input.len());
    let n = input[..pos].parse::<f64>().ok()?;
    Some(
        n * match &input[pos..].to_lowercase()[..] {
            "b" | "" => 1. / 1048576.,
            "kib" => 1. / 1024.,
            "mib" => 1.,
            "gib" => 1024.,
            "kb" => 1e3 / 1048576.,
            "mb" => 1e6 / 1048576.,
            "gb" => 1e9 / 1048576.,
            _ => return None,
        },
    )
}

fn parse(line: &str, engine: &str, root: &Path) -> Option<Value> {
    let mut f = line.split_whitespace();
    let name = f.next()?;
    let cpu = f.next()?.trim_end_matches('%').parse::<f64>().ok()?;
    let mem = memory(f.next()?)?;
    let sleeping = f.next() == Some("1");
    let mut display = name.to_owned();
    let mut managed = engine == "colima";
    if let Some(id) = name.strip_prefix("devnap-")
        && id.len() == 16
        && id.bytes().all(|b| b.is_ascii_hexdigit())
        && let Ok(data) = fs::read(root.join("dashboard/images").join(format!("{id}.json")))
        && let Ok(item) = serde_json::from_slice::<Value>(&data)
        && item["engine"] == engine
        && let Some(label) = item["name"].as_str()
    {
        display = label.into();
        managed = true;
    }
    Some(
        json!({"id":format!("{engine}/{name}"),"name":display,"source":engine,"sleeping":sleeping,"managed":managed,"cpu":cpu,"memory":mem}),
    )
}

fn owners(root: &Path) -> Vec<(u32, String)> {
    let mut result = vec![];
    for path in [root.to_owned(), root.join("local")] {
        for project in fs::read_dir(&path).into_iter().flatten().flatten() {
            if project.file_name().len() != 12 {
                continue;
            }
            for child in fs::read_dir(project.path()).into_iter().flatten().flatten() {
                let dir = child.path();
                if let Ok(f) = File::open(dir.join("active"))
                    && f.try_lock().is_err()
                    && let Ok(s) = fs::read_to_string(dir.join("owner"))
                    && let Ok(pid) = s.parse()
                {
                    result.push((pid, child.file_name().to_string_lossy().to_string()));
                }
            }
        }
    }
    result
}

fn local(root: &Path, services: &[(String, u32)], rows: &mut Vec<Value>) -> Result<()> {
    let agents = owners(root);
    if services.is_empty() && agents.is_empty() {
        return Ok(());
    }
    let mut tree = HashMap::new();
    let mut usage = HashMap::new();
    let mut names = HashMap::new();
    for line in output(
        Command::new("ps")
            .env("LC_ALL", "C")
            .args(["-axo", "pid=,ppid=,%cpu=,rss=,comm="]),
    )?
    .lines()
    {
        let mut parts = line.split_whitespace();
        let (Some(pid), Some(parent), Some(cpu), Some(kib), Some(cmd)) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            continue;
        };
        let (Ok(pid), Ok(parent), Ok(cpu), Ok(kib)) = (
            pid.parse::<u32>(),
            parent.parse::<u32>(),
            cpu.parse::<f64>(),
            kib.parse::<f64>(),
        ) else {
            continue;
        };
        tree.entry(parent).or_insert_with(Vec::new).push(pid);
        usage.insert(pid, (cpu, kib / 1024.));
        names.insert(pid, cmd.to_owned());
    }
    let mut groups: Vec<_> = services
        .iter()
        .map(|(name, pid)| (*pid, name.clone(), "native"))
        .collect();
    for (pid, name) in agents {
        if names
            .get(&pid)
            .is_some_and(|s| s.ends_with("devnap") || s.ends_with("bough"))
        {
            groups.push((pid, name, "agent"));
        }
    }
    let roots: HashSet<_> = groups.iter().map(|g| g.0).collect();
    for (pid, name, source) in groups {
        let mut q = if pid == 0 { vec![] } else { vec![pid] };
        let mut cpu = 0.;
        let mut mem = 0.;
        while let Some(p) = q.pop() {
            if let Some(&(c, m)) = usage.get(&p) {
                cpu += c;
                mem += m;
            }
            if let Some(kids) = tree.get(&p) {
                q.extend(kids.iter().filter(|k| !roots.contains(k)));
            }
        }
        rows.push(json!({"id":format!("{source}/{name}/{pid}"),"name":name,"pid":pid,"managed":true,"source":source,"cpu":cpu,"memory":mem,"sleeping":pid==0}));
    }
    Ok(())
}

pub fn agent_stats() -> Result<Value> {
    let mut rows = vec![];
    local(&home()?, &[], &mut rows)?;
    Ok(json!({"rows": rows}))
}

pub fn stats(services: &[(String, u32)]) -> Result<Value> {
    let root = home()?;
    let mut rows = vec![];
    let mut errors = vec![];
    local(&root, services, &mut rows)?;
    if (cfg!(target_os = "macos") && crate::linux::socket_present())
        || (cfg!(target_os = "linux") && vm_running())
    {
        let runtime = "colima";
        let items = crate::images::records(&root.join("dashboard/images"))?;
        let quick =
            crate::linux::guest(include_str!("sample.sh")).and_then(|mut c| output(&mut c).ok());
        match quick.map(Ok).unwrap_or_else(|| {
            output(engine(runtime)?.args([
                "stats",
                "--all",
                "--no-trunc",
                "--no-stream",
                "--format",
                "{{.Name}} {{.CPUPerc}} {{.MemUsage}}",
            ]))
        }) {
            Ok(lines) => {
                for line in lines.lines().filter(|s| !s.trim().is_empty()) {
                    if let Some(mut row) = parse(line, runtime, &root) {
                        let key = line.split_whitespace().next().unwrap_or_default();
                        if let Some(item) = items.iter().find(|v| {
                            v["engine"] == "colima"
                                && (v["name"] == key
                                    || key.strip_prefix("devnap-").is_some_and(|id| v["id"] == id))
                        }) {
                            row["nest"] = item["nest"].clone();
                        }
                        rows.push(row)
                    } else {
                        errors.push("Invalid service reading");
                    }
                }
            }
            Err(_) => errors.push("Linux metrics unavailable"),
        }
    }
    let sum = |key: &str| rows.iter().filter_map(|r| r[key].as_f64()).sum::<f64>();
    #[cfg(target_os = "macos")]
    let host = crate::host::snapshot(&root, &rows);
    #[cfg(not(target_os = "macos"))]
    let host = Value::Null;
    Ok(json!({"host":host,"cpu":sum("cpu"),"memory":sum("memory"),"rows":rows,"errors":errors}))
}

pub fn vm_running() -> bool {
    if cfg!(target_os = "linux") {
        return find("nerdctl").is_some() && output(crate::linux::engine().arg("info")).is_ok();
    }
    find("colima")
        .is_some_and(|p| output(Command::new(p).args(["status", "--profile", "devnap"])).is_ok())
}
pub fn doctor() -> Result<Value> {
    let root = home()?;
    let disk = crate::dashboard::disk(&root)?;
    let engine_ready = vm_running() && output(engine("colima")?.arg("info")).is_ok();
    let mut report = json!({"disk":disk,"colima":find("colima").is_some(),"engine_ready":engine_ready,
        "desktop":"not detected","containers":[],"volumes":[]});
    if find("docker").is_some() {
        report["desktop"] = json!("unreachable");
        if let Ok(names) = output(engine("docker")?.args(["ps", "-a", "--format", "{{.Names}}"]))
            && let Ok(volumes) = output(engine("docker")?.args(["volume", "ls", "-q"]))
        {
            report["desktop"] = json!("reachable");
            report["containers"] = json!(names.lines().collect::<Vec<_>>());
            report["volumes"] = json!(volumes.lines().collect::<Vec<_>>());
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn units() {
        let row = parse("app 125.4% 1.5GiB / 2GiB", "colima", Path::new(".")).unwrap();
        assert_eq!(row["memory"], 1536.0);
        assert_eq!(row["cpu"], 125.4);
        assert_eq!(row["sleeping"], false);
        let paused = parse("cache 0.0000% 5242880B 1", "colima", Path::new(".")).unwrap();
        assert_eq!(paused["memory"], 5.0);
        assert_eq!(paused["sleeping"], true);
        assert_eq!(memory("256KiB"), Some(0.25));
        assert!(parse("broken -- 0", "docker", Path::new(".")).is_none());
    }
}
