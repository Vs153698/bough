mod budget;
mod dashboard;
mod database;
mod grove;
#[cfg(target_os = "macos")]
mod host;
mod images;
mod linux;
mod metrics;
mod native;
mod plan;
mod proxy;
mod sleep;
mod workspace;

use anyhow::{Context, Result, bail, ensure};
use database::Kind;
use std::{
    env,
    process::{Command, ExitCode},
    sync::atomic::{AtomicI32, Ordering::Relaxed},
    time::Duration,
};
use workspace::Session;

static CHILD: AtomicI32 = AtomicI32::new(0);
extern "C" fn forward(sig: i32) {
    let pid = CHILD.load(Relaxed);
    if pid > 0 {
        unsafe {
            libc::kill(pid, sig);
        }
    }
}

const HELP: &str = "bough init                            Write a starter grove.yaml
bough check [grove.yaml]              Validate a project and preview services
bough up [grove.yaml]                 Set up or resume a Grove
bough ui [PORT] [--no-open]          Open the local service dashboard
bough grove NAME start|stop            Control an app environment
bough disk [--deep]                  Preview local cache space in JSON
bough stats                          Agent and container usage in JSON
bough doctor                         Check local VM and Docker migration status
bough plan                           Detect services without starting anything
bough exec [--name NAME] [--install] -- COMMAND
    Run in place, automatically setting up native services.
bough codex [NAME] | bough claude [NAME]
bough agent NAME [--auto | --manual] [--install] [--idle SECONDS] [-- COMMAND ...]
    Services: --redis --postgres --grafana --prometheus
    Start or resume a named Git worktree. Default command is your shell.
    Start private databases on demand. --keep-awake is the default.
    --idle SECONDS opts in for unscheduled, private database sessions only.
    Example: bough agent frontend --redis -- codex
bough ctl COMMAND ...                Pass through to containerd via nerdctl
bough list                           Show worktrees for this repository
bough vm start [eco|balanced|standard] | status | stop    Optional shared Linux VM
bough build -t TAG -f Dockerfile .   Build in the running VM
bough run [OPTIONS] IMAGE            Run in the VM
bough compose [OPTIONS] up|down      Compose from inside a named session";

fn run() -> Result<i32> {
    let mut args = env::args().skip(1);
    let action = args.next();
    let local = action.as_deref() == Some("exec");
    match action.as_deref() {
        Some("--version" | "-V") => {
            println!("bough {}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
        None | Some("--help" | "-h") => {
            println!("{HELP}");
            return Ok(0);
        }
        Some("ui") => return web::serve(args.collect()),
        Some("bridge") => return web::bridge(),
        Some("disk") => return print_disk(),
        Some("init") => {
            grove::init()?;
            return Ok(0);
        }
        Some(op @ ("up" | "check")) => {
            let path = args.next().unwrap_or_else(|| "grove.yaml".into());
            ensure!(args.next().is_none(), "Expected only a grove.yaml path");
            println!(
                "{}",
                grove::apply(std::path::Path::new(&path), op == "check")?
            );
            return Ok(0);
        }
        Some("nest" | "grove") => {
            let name = args.next().context("Specify a Grove")?;
            let action = args.next().context("Specify start or stop")?;
            println!(
                "{}",
                images::nest(&workspace::home()?.join("dashboard/images"), &name, &action)?
            );
            return Ok(0);
        }
        Some("stats") => {
            println!("{}", metrics::stats(&[])?);
            return Ok(0);
        }
        Some("doctor") => {
            println!("{}", metrics::doctor()?);
            return Ok(0);
        }
        Some("plan") => {
            println!("{}", plan::Plan::scan(&env::current_dir()?)?.describe());
            return Ok(0);
        }
        Some("list") => return workspace::list(),
        Some(action @ ("vm" | "build" | "run" | "compose")) => {
            return linux::run(action, args.collect());
        }
        Some("agent" | "exec" | "codex" | "claude") => {}
        Some("ctl") => return linux::run("ctl", args.collect()),
        _ => bail!("{HELP}"),
    }
    let shortcut = matches!(action.as_deref(), Some("codex" | "claude"));
    let mut name = if local {
        "default".into()
    } else if shortcut {
        args.next().unwrap_or_else(|| action.clone().unwrap())
    } else {
        args.next().context("missing name")?
    };
    let mut selected = plan::Plan::default();
    let mut idle = 0u64;
    let mut keep_awake = false;
    let mut auto = None;
    let mut install = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => break,
            "--redis" | "--postgres" | "--grafana" | "--prometheus" => selected.add(&arg[2..])?,
            "--name" if local => name = args.next().context("Missing name")?,
            "--manual" => auto = Some(false),
            "--auto" => auto = Some(true),
            "--install" => install = true,
            "--keep-awake" => keep_awake = true,
            "--idle" => {
                idle = args.next().context("Missing idle seconds")?.parse()?;
                ensure!(idle > 0, "Idle seconds must be positive");
            }
            _ => bail!("Unknown option {arg}. Use -- before the command"),
        }
    }
    if keep_awake {
        idle = 0;
    }
    let bin = if shortcut {
        action.unwrap()
    } else if local {
        args.next().context("Use bough exec -- COMMAND")?
    } else {
        args.next()
            .unwrap_or_else(|| env::var("SHELL").unwrap_or("/bin/sh".into()))
    };
    let s = Session::open(&name, local)?;
    if auto.unwrap_or(
        selected.services.is_empty() && (local || matches!(bin.as_str(), "codex" | "claude")),
    ) {
        let detected = plan::Plan::scan(&s.tree)?;
        detected.warn();
        selected.services.extend(detected.services);
        selected.majors = detected.majors;
    }
    for id in &selected.services {
        if !plan::available(id) {
            if install {
                native::install(id)?;
            } else if local {
                bail!(
                    "{id} missing. Use --install for native Homebrew setup or specify the services you need."
                );
            } else {
                eprintln!("Bough: {id} unavailable. Use --install to add it.");
            }
        }
    }
    let tmp = s.base.join("tmp");
    workspace::mkdir(&tmp)?;
    let key = s
        .base
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy();
    let mut cmd = Command::new(&bin);
    cmd.args(args)
        .current_dir(&s.tree)
        .env("PWD", &s.tree)
        .env("TMPDIR", &tmp)
        .env("DEVNAP_PROJECT", format!("devnap-{key}-{name}"))
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("BOUGH_RUNTIME", "native")
        .env("DEVNAP_AGENT", &name)
        .env("PORT", s.port.to_string())
        .env("HOST", "127.0.0.1")
        .env_remove("DATABASE_URL")
        .env_remove("REDIS_URL");
    let mut proxies = vec![];
    let mut monitoring = vec![];
    let mut locks = vec![];
    let mut ready = vec![];
    cmd.env_remove("GRAFANA_URL").env_remove("PROMETHEUS_URL");
    for id in selected.services.iter().filter(|id| plan::available(id)) {
        if id == "redis" || id == "postgresql" {
            let kind = if id == "redis" {
                Kind::Redis
            } else {
                Kind::Postgres
            };
            proxies.push(proxy::Proxy::bind(
                kind,
                &s.base,
                &mut cmd,
                Duration::from_secs(idle),
                0,
                selected.majors.get(id).copied(),
            )?);
        } else {
            let (port, lock) = workspace::reserve_port()?;
            let service = native::Native::start(&s.base, id, port, Duration::ZERO)?;
            cmd.env(format!("{}_URL", id.to_uppercase()), &service.url);
            locks.push(lock);
            monitoring.push(service);
        }
        ready.push(id.as_str());
    }
    cmd.env("DEVNAP_SERVICES", ready.join(","));
    if !ready.is_empty() {
        eprintln!("Bough services: {}", ready.join(", "));
    }
    eprintln!("{} · {} · PORT={}", name, s.tree.display(), s.port);
    // The interactive child shares the terminal and receives terminal signals directly.
    unsafe {
        for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            libc::signal(sig, forward as *const () as libc::sighandler_t);
        }
    }
    let info = serde_json::json!({"name":name,"port":s.port,"path":s.tree,"tool":std::path::Path::new(&bin).file_name().unwrap_or_default().to_string_lossy(),"project":env::current_dir()?,"services":ready,"local":local,"runtime":"native","idleSeconds":idle,"vmRequested":false});
    std::fs::write(s.base.join("session.json"), info.to_string())?;
    let mut child = cmd.spawn().with_context(|| format!("start {bin}"))?;
    CHILD.store(child.id() as i32, Relaxed);
    let status = child.wait()?;
    CHILD.store(0, Relaxed);
    Ok(status.code().unwrap_or(1))
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("bough: {e:#}");
            ExitCode::FAILURE
        }
    }
}
