use anyhow::{Context, Result, bail, ensure};
use std::{
    env,
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    net::TcpListener,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Command,
};

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .context("run git")?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8(out.stdout)?.trim_end().to_owned())
}

pub fn mkdir(dir: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    Ok(())
}

pub fn home() -> Result<PathBuf> {
    let path = match env::var_os("DEVNAP_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env::var_os("HOME").context("missing HOME")?).join(".devnap"),
    };
    mkdir(&path)?;
    Ok(path.canonicalize()?)
}

fn repo(dir: &Path) -> Result<PathBuf> {
    Ok(dir
        .join(git(dir, &["rev-parse", "--git-common-dir"])?)
        .canonicalize()?)
}

pub fn project() -> Result<PathBuf> {
    let mut hash = DefaultHasher::new();
    repo(Path::new("."))?.hash(&mut hash);
    Ok(home()?.join(format!("{:012x}", hash.finish() & 0xffffffffffff)))
}

pub fn reserve_port() -> Result<(u16, File)> {
    let dir = home()?.join(".ports");
    mkdir(&dir)?;
    for _ in 0..100 {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let f = File::create(dir.join(port.to_string()))?;
        if f.try_lock().is_ok() {
            return Ok((port, f));
        }
    }
    bail!("could not reserve a port")
}

pub struct Session {
    pub base: PathBuf,
    pub tree: PathBuf,
    pub port: u16,
    _locks: [File; 2],
}

impl Session {
    pub fn open(name: &str, local: bool) -> Result<Self> {
        ensure!(
            name.len() <= 40
                && name.starts_with(|c: char| c.is_ascii_lowercase())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b)),
            "use a lowercase name like api-fix or agent2"
        );
        let base = if local {
            let mut hash = DefaultHasher::new();
            env::current_dir()?.hash(&mut hash);
            home()?
                .join("local")
                .join(format!("{:012x}", hash.finish() & 0xffffffffffff))
                .join(name)
        } else {
            project()?.join(name)
        };
        mkdir(&base)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(base.join("active"))?;
        lock.try_lock()
            .context("this agent already has an active session")?;
        fs::write(base.join("owner"), std::process::id().to_string())?;
        let tree = if local {
            env::current_dir()?
        } else {
            base.join("work")
        };
        let branch = format!("devnap/{name}");
        if !local && !tree.try_exists()? {
            let root = Path::new(".");
            ensure!(
                git(root, &["branch", "--list", &branch])?.is_empty(),
                "{branch} exists. Pick a different name"
            );
            git(
                root,
                &[
                    "worktree",
                    "add",
                    "-b",
                    &branch,
                    tree.to_str().context("non UTF-8 path")?,
                    "HEAD",
                ],
            )?;
        } else if !local {
            ensure!(
                tree.join(".git").is_file()
                    && repo(&tree)? == repo(Path::new("."))?
                    && git(&tree, &["branch", "--show-current"])? == branch,
                "check the repository and branch at {} before resuming",
                tree.display()
            );
        }
        let (port, port_lock) = reserve_port()?;
        Ok(Self {
            base,
            tree,
            port,
            _locks: [lock, port_lock],
        })
    }
}

pub fn list() -> Result<i32> {
    let root = project()?;
    let mut entries = vec![];
    if root.is_dir() {
        for item in fs::read_dir(root)? {
            let dir = item?.path();
            if dir.join("work/.git").is_file() {
                let lock = File::open(dir.join("active"))?;
                let state = if lock.try_lock().is_ok() {
                    "stopped"
                } else {
                    "running"
                };
                let name = dir.file_name().unwrap().to_string_lossy();
                entries.push(format!(
                    "{name:16} {state:8} {}",
                    dir.join("work").display()
                ));
            }
        }
    }
    entries.sort();
    if entries.is_empty() {
        println!("No sessions for this repository. Try bough agent one");
    }
    for line in entries {
        println!("{line}");
    }
    Ok(0)
}
