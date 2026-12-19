//! On-demand, user-scoped cache inventory. Clients can only reference a short-lived
//! server snapshot by opaque token and category index, never submit deletion paths.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};
const AGE: Duration = Duration::from_secs(30 * 86400);
const LIMIT: usize = 100_000;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Brew,
    Npm,
    Pip,
    Cargo,
    Go,
    Electron,
    Web,
    Module,
    SimulatorLog,
    GradleLog,
    NpmLog,
    AndroidLog,
    UvIndex,
    Thumbnail,
    Inspect,
}
struct Group {
    title: &'static str,
    root: PathBuf,
    kind: Kind,
}
struct Item {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    inode: u64,
}
struct Report {
    group: Group,
    files: Vec<Item>,
    bytes: u64,
    visited: usize,
    skipped: usize,
    truncated: bool,
}
struct Snapshot {
    token: String,
    start: Instant,
    groups: Vec<Report>,
}
#[derive(Default)]
pub struct Scanner(Mutex<Option<Snapshot>>);

fn groups(home: &Path) -> Vec<Group> {
    let mut out = vec![];
    let mut add = |title, dir: &str, kind| {
        out.push(Group {
            title,
            root: home.join(dir),
            kind,
        })
    };
    let app_dir = if cfg!(windows) {
        "AppData/Roaming"
    } else if cfg!(target_os = "macos") {
        "Library/Application Support"
    } else {
        ".config"
    };
    for (title, dir) in [
        ("VS Code web cache", "Code"),
        ("Cursor web cache", "Cursor"),
        ("Slack web cache", "Slack"),
        ("Discord web cache", "discord"),
        ("Claude web cache", "Claude"),
        ("Codex web cache", "Codex"),
    ] {
        add(
            title,
            &format!("{app_dir}/{dir}/Cache/Cache_Data"),
            Kind::Web,
        );
    }
    let (chrome, edge, npm) = if cfg!(windows) {
        (
            "AppData/Local/Google/Chrome/User Data",
            "AppData/Local/Microsoft/Edge/User Data",
            "AppData/Local/npm-cache",
        )
    } else if cfg!(target_os = "macos") {
        (
            "Library/Caches/Google/Chrome",
            "Library/Caches/Microsoft Edge",
            ".npm",
        )
    } else {
        (".cache/google-chrome", ".cache/microsoft-edge", ".npm")
    };
    add(
        "Chrome web cache",
        &format!("{chrome}/Default/Cache/Cache_Data"),
        Kind::Web,
    );
    add(
        "Edge web cache",
        &format!("{edge}/Default/Cache/Cache_Data"),
        Kind::Web,
    );
    add("npm debug logs", &format!("{npm}/_logs"), Kind::NpmLog);
    add("Gradle daemon logs", ".gradle/daemon", Kind::GradleLog);
    add("Android emulator logs", ".android/avd", Kind::AndroidLog);
    for sub in [
        "simple-v20",
        "simple-v21",
        "simple-v22",
        "simple-v23",
        "simple-v24",
        "simple-v25",
        "simple-v26",
    ] {
        let base = if cfg!(windows) {
            "AppData/Local/uv/cache"
        } else {
            ".cache/uv"
        };
        add(
            "uv package index",
            &format!("{base}/{sub}/pypi"),
            Kind::UvIndex,
        );
    }
    add("Cargo downloads", ".cargo/registry/cache", Kind::Cargo);
    if cfg!(windows) {
        add(
            "npm downloads",
            "AppData/Local/npm-cache/_cacache/content-v2/sha512",
            Kind::Npm,
        );
        add(
            "pip downloads",
            "AppData/Local/pip/Cache/http-v2",
            Kind::Pip,
        );
        add("Go build cache", "AppData/Local/go-build", Kind::Go);
        add(
            "Electron downloads",
            "AppData/Local/electron/Cache",
            Kind::Electron,
        );
        add(
            "Playwright browsers",
            "AppData/Local/ms-playwright",
            Kind::Inspect,
        );
        add("Temporary files", "AppData/Local/Temp", Kind::Inspect);
        add("Crash dumps", "AppData/Local/CrashDumps", Kind::Inspect);
    } else {
        add(
            "npm downloads",
            ".npm/_cacache/content-v2/sha512",
            Kind::Npm,
        );
        if cfg!(target_os = "macos") {
            add(
                "Homebrew downloads",
                "Library/Caches/Homebrew/downloads",
                Kind::Brew,
            );
            add("pip downloads", "Library/Caches/pip/http-v2", Kind::Pip);
            add("Go build cache", "Library/Caches/go-build", Kind::Go);
            add(
                "Xcode build data",
                "Library/Developer/Xcode/DerivedData",
                Kind::Inspect,
            );
            add(
                "Simulator data",
                "Library/Developer/CoreSimulator",
                Kind::Inspect,
            );
            add(
                "Electron downloads",
                "Library/Caches/electron",
                Kind::Electron,
            );
            add(
                "Playwright browsers",
                "Library/Caches/ms-playwright",
                Kind::Inspect,
            );
            add(
                "iOS device support",
                "Library/Developer/Xcode/iOS DeviceSupport",
                Kind::Inspect,
            );
            add(
                "Xcode module cache",
                "Library/Developer/Xcode/DerivedData/ModuleCache.noindex",
                Kind::Module,
            );
            add(
                "Xcode simulator logs",
                "Library/Logs/CoreSimulator",
                Kind::SimulatorLog,
            );
            add("CocoaPods cache", "Library/Caches/CocoaPods", Kind::Inspect);
            add("App logs", "Library/Logs", Kind::Inspect);
            add(
                "Device backups",
                "Library/Application Support/MobileSync/Backup",
                Kind::Inspect,
            );
        } else {
            add("pip downloads", ".cache/pip/http-v2", Kind::Pip);
            add("Go build cache", ".cache/go-build", Kind::Go);
            add("Electron downloads", ".cache/electron", Kind::Electron);
            add("Playwright browsers", ".cache/ms-playwright", Kind::Inspect);
            add("Thumbnails", ".cache/thumbnails", Kind::Thumbnail);
            add("Local logs", ".local/state/log", Kind::Inspect);
        }
    }
    add("uv package files", ".cache/uv/archive-v0", Kind::Inspect);
    add("Android emulators", ".android/avd", Kind::Inspect);
    add("Gradle caches", ".gradle/caches", Kind::Inspect);
    out
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn recognized(kind: Kind, p: &Path) -> bool {
    let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let depth = p.components().count();
    match kind {
        Kind::Npm => {
            depth == 3
                && hex(name, 124)
                && p.iter()
                    .take(2)
                    .all(|s| s.to_str().is_some_and(|s| hex(s, 2)))
        }
        Kind::Cargo => {
            depth == 2
                && name.ends_with(".crate")
                && p.starts_with("index.crates.io-1949cf8c6b5b557f")
        }
        Kind::Pip => {
            depth == 6
                && hex(name.strip_suffix(".body").unwrap_or(name), 56)
                && p.iter()
                    .take(5)
                    .all(|s| s.to_str().is_some_and(|s| hex(s, 1)))
        }
        Kind::Brew => {
            depth == 1
                && name.split_once("--").is_some_and(|(digest, rest)| {
                    hex(digest, 64)
                        && (rest.ends_with(".bottle.tar.gz")
                            || rest.ends_with(".bottle_manifest.json"))
                })
        }
        Kind::Go => {
            depth == 2
                && name
                    .rsplit_once('-')
                    .is_some_and(|(h, s)| hex(h, 64) && matches!(s, "a" | "d"))
        }
        Kind::Electron => {
            depth == 2
                && p.iter()
                    .next()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| hex(s, 64))
                && name.starts_with("electron-v")
                && name.ends_with(".zip")
        }
        Kind::Web => {
            depth == 1
                && name
                    .split_once('_')
                    .is_some_and(|(h, i)| hex(h, 16) && matches!(i, "0" | "1" | "s"))
        }
        Kind::Module => depth <= 2 && (name.ends_with(".pcm") || name.ends_with(".swiftmodule")),
        Kind::Thumbnail => depth == 2 && name.strip_suffix(".png").is_some_and(|s| hex(s, 32)),
        Kind::GradleLog => {
            depth == 2
                && name
                    .strip_prefix("daemon-")
                    .and_then(|s| s.strip_suffix(".out.log"))
                    .is_some_and(|s| s.parse::<u32>().is_ok())
        }
        Kind::NpmLog => depth == 1 && name.ends_with("-debug-0.log") && name.starts_with("20"),
        Kind::SimulatorLog => {
            depth <= 2
                && (name == "system.log"
                    || (name.starts_with("system.log.") && name.ends_with(".gz"))
                    || name == "CoreSimulator.log")
        }
        Kind::AndroidLog => {
            depth == 2
                && matches!(
                    name,
                    "emulator.log" | "emulator.log.old" | "qemu.log" | "logcat.log"
                )
                && p.iter()
                    .next()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.ends_with(".avd"))
        }
        Kind::UvIndex => depth == 1 && name.ends_with(".rkyv"),
        Kind::Inspect => false,
    }
}
fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.is_symlink() || (meta.is_file() && meta.nlink() != 1)
    }
}
fn direct(path: &Path) -> bool {
    path.ancestors()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| !linked(&m)))
}
fn inspect(group: Group, now: SystemTime, deep: bool) -> Report {
    let limit = if group.kind == Kind::Inspect && !deep {
        2048
    } else {
        LIMIT
    };
    let mut r = Report {
        group,
        files: vec![],
        bytes: 0,
        visited: 0,
        skipped: 0,
        truncated: false,
    };
    if !direct(&r.group.root) {
        r.skipped += 1;
        return r;
    }
    let mut todo = vec![(r.group.root.clone(), 0)];
    while let Some((dir, depth)) = todo.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            r.skipped += 1;
            continue;
        };
        for file in entries {
            if r.visited >= limit {
                r.truncated = true;
                return r;
            }
            r.visited += 1;
            let Ok(file) = file else {
                r.skipped += 1;
                continue;
            };
            let Ok(meta) = file.metadata() else {
                r.skipped += 1;
                continue;
            };
            if linked(&meta) {
                r.skipped += 1;
                continue;
            }
            let path = file.path();
            if meta.is_dir() {
                if r.group.kind == Kind::AndroidLog && depth > 0 {
                    continue;
                }
                if depth < 18 {
                    todo.push((path, depth + 1));
                } else {
                    r.truncated = true
                }
                continue;
            }
            if !meta.is_file() || meta.len() == 0 {
                continue;
            }
            if r.group.kind == Kind::Inspect {
                r.bytes = r.bytes.saturating_add(meta.len());
                continue;
            }
            let Ok(modified) = meta.modified() else {
                r.skipped += 1;
                continue;
            };
            if now.duration_since(modified).unwrap_or_default() < AGE
                || !recognized(r.group.kind, path.strip_prefix(&r.group.root).unwrap())
            {
                continue;
            }
            r.bytes += meta.len();
            r.files.push(Item {
                path,
                size: meta.len(),
                modified,
                #[cfg(unix)]
                inode: std::os::unix::fs::MetadataExt::ino(&meta),
            });
        }
    }
    r.files.sort_unstable_by_key(|f| std::cmp::Reverse(f.size));
    r
}
fn unchanged(f: &Item) -> bool {
    if !direct(&f.path) {
        return false;
    }
    let Ok(m) = fs::symlink_metadata(&f.path) else {
        return false;
    };
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::ino(&m) != f.inode {
        return false;
    }
    m.is_file() && !linked(&m) && m.len() == f.size && m.modified().ok() == Some(f.modified)
}
impl Scanner {
    pub fn request(&self, b: &Value) -> Result<Value> {
        let mut guard = self
            .0
            .try_lock()
            .map_err(|_| anyhow::anyhow!("A disk operation is already running"))?;
        if b["op"] == "disk_scan" {
            let start = Instant::now();
            let home = std::env::home_dir()
                .context("Missing user directory")?
                .canonicalize()?;
            let mut jobs = groups(&home);
            jobs.retain(|g|!matches!(fs::symlink_metadata(&g.root),Err(e) if e.kind()==std::io::ErrorKind::NotFound));
            let now = SystemTime::now();
            let deep = b["deep"] == true;
            let queue = Mutex::new(jobs);
            let mut reports = std::thread::scope(|scope| {
                let workers: Vec<_> = (0..3)
                    .map(|_| {
                        scope.spawn(|| {
                            let mut found = vec![];
                            loop {
                                let Some(job) = queue.lock().unwrap().pop() else {
                                    break;
                                };
                                found.push(inspect(job, now, deep));
                            }
                            found
                        })
                    })
                    .collect();
                workers
                    .into_iter()
                    .flat_map(|w| w.join().unwrap())
                    .collect::<Vec<_>>()
            });
            reports.sort_by_key(|r| (r.group.kind == Kind::Inspect, std::cmp::Reverse(r.bytes)));
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes)
                .map_err(|_| anyhow::anyhow!("Cannot start a disk preview"))?;
            let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            let rows:Vec<_>=reports.iter().enumerate().map(|(id,r)|json!({"id":id,"title":r.group.title,"path":r.group.root,"review":r.group.kind==Kind::Inspect,"bytes":r.bytes,"count":r.files.len(),"visited":r.visited,"skipped":r.skipped,"partial":r.truncated,"examples":r.files.iter().take(5).map(|v|json!({"path":v.path,"bytes":v.size})).collect::<Vec<_>>() })).collect();
            let res = json!({"deep":deep,"token":token,"groups":rows,"ms":start.elapsed().as_millis(),"os":std::env::consts::OS});
            *guard = Some(Snapshot {
                token,
                start,
                groups: reports,
            });
            return Ok(res);
        }
        let snap = guard.as_ref().context("Scan again before cleanup")?;
        ensure!(
            b["op"] == "disk_trash"
                && b["token"] == snap.token
                && b["confirmed"] == true
                && snap.start.elapsed() < Duration::from_secs(600),
            "Preview expired or not confirmed. Scan again."
        );
        let selection = b["groups"].as_array().context("Select cache groups")?;
        ensure!(
            !selection.is_empty() && selection.len() <= snap.groups.len(),
            "Invalid selection"
        );
        let mut ids = std::collections::BTreeSet::new();
        for id in selection {
            let i = id.as_u64().context("Unknown category")? as usize;
            ensure!(
                ids.insert(i)
                    && snap
                        .groups
                        .get(i)
                        .is_some_and(|r| r.group.kind != Kind::Inspect && !r.files.is_empty()),
                "Invalid cache category"
            );
        }
        let snap = guard.take().unwrap();
        let ctx = trash::TrashContext::new();
        #[cfg(target_os = "macos")]
        let ctx = {
            use trash::macos::{DeleteMethod, TrashContextExtMacos};
            let mut c = ctx;
            c.set_delete_method(DeleteMethod::NsFileManager);
            c
        };
        let (mut moved, mut skipped, mut bytes) = (0usize, 0usize, 0u64);
        for i in ids {
            for f in &snap.groups[i].files {
                if unchanged(f) && ctx.delete(&f.path).is_ok() {
                    moved += 1;
                    bytes += f.size;
                } else {
                    skipped += 1
                }
            }
        }
        Ok(json!({"moved":moved,"skipped":skipped,"bytes":bytes}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters() {
        let digest = "a".repeat(64);
        assert!(recognized(
            Kind::Brew,
            Path::new(&format!("{digest}--foo.bottle.tar.gz"))
        ));
        assert!(!recognized(
            Kind::Brew,
            Path::new("important.bottle.tar.gz")
        ));
        assert!(!recognized(Kind::Npm, Path::new("aa/ab/.env")));
        assert!(!recognized(Kind::Inspect, Path::new("user.db")));
        assert!(!recognized(Kind::Web, Path::new("Cookies")));
        assert!(recognized(Kind::Web, Path::new("abcdef1234567890_0")));
        assert!(recognized(
            Kind::AndroidLog,
            Path::new("phone.avd/emulator.log")
        ));
        for n in [
            "userdata.img",
            "cache.img.qcow2",
            "encryptionkey.img",
            "sdcard.img",
            "snapshots/default_boot/ram.img",
        ] {
            assert!(!recognized(
                Kind::AndroidLog,
                &Path::new("phone.avd").join(n)
            ));
        }
        assert!(recognized(Kind::Module, Path::new("A12/Foo.pcm")));
        assert!(!recognized(Kind::Module, Path::new("A12/Foo.swift")));
    }
    #[test]
    fn age_and_changes() {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("bough-fixture-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join(format!("{}--test.bottle.tar.gz", "a".repeat(64)));
        fs::write(&path, "one").unwrap();
        let group = || Group {
            title: "Fixture",
            root: dir.clone(),
            kind: Kind::Brew,
        };
        assert_eq!(inspect(group(), SystemTime::now(), false).bytes, 0);
        let scan = inspect(
            group(),
            SystemTime::now() + AGE + Duration::from_secs(2),
            false,
        );
        assert_eq!(scan.bytes, 3);
        fs::write(&path, "more").unwrap();
        assert!(!unchanged(&scan.files[0]));
        let scanner = Scanner(Mutex::new(Some(Snapshot {
            token: "one".into(),
            start: Instant::now(),
            groups: vec![scan],
        })));
        let mut req = json!({"op":"disk_trash","groups":[0],"token":"one"});
        assert!(scanner.request(&req).is_err());
        req["confirmed"] = json!(true);
        assert_eq!(scanner.request(&req).unwrap()["skipped"], 1);
        assert!(scanner.request(&req).is_err());
        assert!(path.exists());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
