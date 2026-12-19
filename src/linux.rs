//! Explicit Dockerfile fallback. Only the dedicated "devnap" profile is addressed.
use anyhow::{Context, Result, bail, ensure};
use std::{env, process::Command};

pub fn tool() -> &'static str {
    if cfg!(target_os = "macos") {
        "colima"
    } else {
        "nerdctl"
    }
}
pub fn engine() -> Command {
    let mut cmd = Command::new(crate::native::find(tool()).unwrap_or_else(|| tool().into()));
    if cfg!(target_os = "macos") {
        cmd.args(["nerdctl", "--profile", "devnap", "--"]);
    } else {
        cmd.args(["--namespace", "bough"]);
    }
    cmd
}

pub fn run(action: &str, args: Vec<String>) -> Result<i32> {
    let mut cmd = if action == "vm" {
        Command::new("colima")
    } else {
        engine()
    };
    if action == "vm" {
        ensure!(
            args.len() == 1 || (args.len() == 2 && args[0] == "start"),
            "usage: bough vm start [eco|balanced|standard] | status | stop"
        );
        let policy = env::var("BOUGH_VM").unwrap_or_else(|_| "on-demand".to_string());
        let size = match args.get(1).map(String::as_str) {
            Some("eco") => Some("1"),
            Some("balanced") => Some("1.5"),
            Some("standard") => Some("2"),
            None => None,
            _ => bail!("Unknown VM profile"),
        };
        if args[0] == "start" {
            ensure!(policy != "off", "VM starts are disabled by BOUGH_VM=off");
            ensure!(
                !socket_present() || size.is_none(),
                "Stop the VM explicitly before resizing"
            );
        }
        if !cfg!(target_os = "macos") {
            ensure!(
                args[0] == "status",
                "Linux uses a configured containerd runtime. Manage it with your system service manager."
            );
            return Ok(engine().arg("info").status()?.code().unwrap_or(1));
        }
        match args[0].as_str() {
            "start" => {
                cmd.args([
                    "start",
                    "--profile",
                    "devnap",
                    "--runtime",
                    "containerd",
                    "--vm-type",
                    "vz",
                ]);
                // Never reset an existing profile's disk size or RAM on first use.
                let existing = env::var_os("HOME").is_some_and(|h| {
                    std::path::Path::new(&h)
                        .join(".colima/devnap/colima.yaml")
                        .is_file()
                });
                if !existing {
                    cmd.args(["--cpu", "2", "--disk", "12"]);
                }
                if let Some(memory) = size.or(if existing { None } else { Some("1.5") }) {
                    cmd.args(["--memory", memory]);
                }
                &mut cmd
            }
            "status" | "stop" => cmd.args([&args[0], "--profile", "devnap"]),
            _ => bail!("usage: bough vm start|status|stop"),
        };
    } else {
        if action != "ctl" {
            cmd.arg(action);
        }
        if action == "compose" {
            let name =
                env::var("DEVNAP_PROJECT").context("run bough compose inside a Bough session")?;
            cmd.args(["--project-name", &name]);
        }
        cmd.args(args);
    }
    let status = cmd.status().context(
        "Install the Linux runtime first. Use Colima on macOS or nerdctl with containerd on Linux.",
    )?;
    Ok(status.code().unwrap_or(1))
}

// Use the dedicated profile's existing multiplexed connection only. Never
// establish a new connection or consult the user's general SSH configuration.
pub fn guest(script: &'static str) -> Option<Command> {
    use std::{os::unix::fs::FileTypeExt, path::PathBuf};
    if !cfg!(target_os = "macos") {
        return None;
    }
    let sock = PathBuf::from(env::var_os("HOME")?).join(".colima/_lima/colima-devnap/ssh.sock");
    if !sock.symlink_metadata().ok()?.file_type().is_socket() {
        return None;
    }
    let mut cmd = Command::new("/usr/bin/ssh");
    cmd.stdin(std::process::Stdio::null())
        .args(["-T", "-F", "/dev/null", "-S"])
        .arg(sock)
        .args(["-o", "ProxyCommand=false", "lima-colima-devnap"])
        .arg(format!(
            "exec bash -c '{}' bough colima",
            script.replace(char::from(39), "'\\''")
        ));
    Some(cmd)
}

pub fn socket_present() -> bool {
    use std::os::unix::fs::FileTypeExt;
    env::var_os("HOME").is_some_and(|h| {
        std::path::Path::new(&h)
            .join(".colima/devnap/containerd.sock")
            .metadata()
            .is_ok_and(|m| m.file_type().is_socket())
    })
}
