//! macOS physical footprint ledger. Guest cgroups are already inside VZ.
//! Never add the process ledger to the host-wide page counters.
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    process::Command,
};
const MIB: f64 = 1048576.;

fn footprint(pid: u32) -> Option<f64> {
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::uninit();
    // SAFETY: proc_pid_rusage writes the requested v2 structure on success.
    unsafe {
        if libc::proc_pid_rusage(
            pid.try_into().ok()?,
            libc::RUSAGE_INFO_V2,
            info.as_mut_ptr().cast(),
        ) != 0
        {
            return None;
        }
        Some(info.assume_init().ri_phys_footprint as f64 / MIB)
    }
}

fn system() -> Option<Value> {
    let out = Command::new("/usr/bin/vm_stat").output().ok()?;
    let text = std::str::from_utf8(&out.stdout).ok()?;
    let size = text
        .lines()
        .next()?
        .split("size of ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()?;
    let field = |key: &str| {
        text.lines().find_map(|l| {
            l.strip_prefix(key)?
                .trim()
                .trim_end_matches('.')
                .parse::<f64>()
                .ok()
        })
    };
    let compressed = field("Pages occupied by compressor:")?;
    let used = compressed + field("Anonymous pages:")? + field("Pages wired down:")?;
    let out = Command::new("/usr/sbin/sysctl")
        .args([
            "-n",
            "hw.memsize",
            "kern.memorystatus_vm_pressure_level",
            "vm.swapusage",
        ])
        .output()
        .ok()?;
    let mut values = std::str::from_utf8(&out.stdout).ok()?.lines();
    let total = values.next()?.parse::<f64>().ok()? / MIB;
    let pressure = match values.next()? {
        "1" => "normal",
        "2" => "warning",
        "4" => "critical",
        _ => "unknown",
    };
    let swap = values
        .next()?
        .split("used =")
        .nth(1)?
        .split_whitespace()
        .next()?
        .strip_suffix('M')?
        .parse::<f64>()
        .ok()?;
    Some(
        json!({"totalMiB":total,"usedEstimateMiB":used*size/MIB,"compressedMiB":compressed*size/MIB,"pressure":pressure,"swapMiB":swap,"swapOutMiB":field("Swapouts:")?*size/MIB}),
    )
}

fn locked_owner(dir: &Path) -> Option<u32> {
    let file = fs::File::open(dir.join("active")).ok()?;
    if file.try_lock().is_ok() {
        return None;
    }
    fs::read_to_string(dir.join("owner"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn descendants(roots: &[u32], tree: &HashMap<u32, Vec<u32>>, seen: &mut HashSet<u32>) -> Vec<u32> {
    let mut todo = roots.to_vec();
    let mut result = Vec::new();
    while let Some(pid) = todo.pop() {
        if pid > 0 && seen.insert(pid) {
            result.push(pid);
            if let Some(kids) = tree.get(&pid) {
                todo.extend(kids)
            }
        }
    }
    result
}

pub fn snapshot(root: &Path, rows: &[Value]) -> Option<Value> {
    let mut tree: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut names = HashMap::new();
    let sampler = Command::new("/bin/ps")
        .args(["-axo", "pid=,ppid=,comm="])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    let sampler_pid = sampler.id();
    let out = sampler.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    for line in std::str::from_utf8(&out.stdout).ok()?.lines() {
        let mut f = line.split_whitespace();
        let (Some(pid), Some(ppid), Some(name)) = (
            f.next().and_then(|x| x.parse::<u32>().ok()),
            f.next().and_then(|x| x.parse::<u32>().ok()),
            f.next(),
        ) else {
            continue;
        };
        // The snapshot command is transient and has exited by construction.
        if pid == sampler_pid {
            continue;
        }
        tree.entry(ppid).or_default().push(pid);
        names.insert(pid, name);
    }
    let owner = locked_owner(&root.join("dashboard"));
    let dashboard = owner.filter(|p| {
        names
            .get(p)
            .is_some_and(|n| n.ends_with("/bough") || n.ends_with("/devnap"))
    });
    let mut agents = vec![];
    let mut native = vec![];
    for row in rows {
        if let Some(pid) = row["pid"].as_u64() {
            if row["source"] == "agent" {
                agents.push(pid as u32)
            } else if row["source"] == "native" {
                native.push(pid as u32)
            }
        }
    }
    let base = std::path::PathBuf::from(std::env::var_os("HOME")?).join(".colima/_lima");
    let dir = base.join("colima-devnap");
    let mut vm = Vec::new();
    let mut state = "off";
    let mut complete = owner == dashboard;
    if dir.join("ha.pid").exists() || crate::linux::socket_present() {
        state = "unverified";
        // A matching executable name alone cannot identify a VM on a Mac
        // with Docker Desktop or multiple Colima profiles.
        if let Ok(output) = Command::new("/usr/sbin/lsof")
            .args(["-nP", "-Fp"])
            .arg(dir.join("disk"))
            .arg(base.join("_disks/colima-devnap/datadisk"))
            .output()
        {
            for pid in String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|l| l.strip_prefix('p')?.parse::<u32>().ok())
            {
                if names
                    .get(&pid)
                    .is_some_and(|x| x.contains("com.apple.Virtualization.VirtualMachine"))
                {
                    vm.push(pid);
                    state = "running";
                }
            }
        }
        // Lima usernet and the SSH master can be siblings rather than
        // children of the profile host agent. Only charge exact profile paths.
        if let Ok(out) = Command::new("/bin/ps")
            .args(["-axo", "pid=,args="])
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let Some((id, args)) = line.trim_start().split_once(' ') else {
                    continue;
                };
                let Ok(pid) = id.parse::<u32>() else { continue };
                let Some(bin) = names.get(&pid) else { continue };
                if (bin.ends_with("limactl") || bin.ends_with("ssh") || bin.ends_with("ssh:"))
                    && (args.contains(&format!("{}/", dir.display()))
                        || args.contains(&format!("{}/_networks/user-v2/user-v2", base.display()))
                            && args.contains("colima-devnap"))
                {
                    vm.push(pid);
                }
            }
        }
        if let Some(pid) = fs::read_to_string(dir.join("ha.pid"))
            .ok()
            .and_then(|p| p.trim().parse::<u32>().ok())
            && names
                .get(&pid)
                .is_some_and(|name| name.ends_with("limactl"))
        {
            vm.push(pid)
        } else {
            complete = false
        }
        complete &= state == "running";
    }
    let mut seen = HashSet::new();
    let mut charge = |roots: &[u32]| {
        let mut mib = 0.;
        for pid in descendants(roots, &tree, &mut seen) {
            if let Some(n) = footprint(pid) {
                mib += n
            } else {
                complete = false
            }
        }
        mib
    };
    let vm_mib = charge(&vm);
    let native_mib = charge(&native);
    let agent_mib = charge(&agents);
    let dashboard_mib = charge(dashboard.as_slice());
    let total = vm_mib + native_mib + agent_mib + dashboard_mib;
    Some(
        json!({"system":system(),"vmState":state,"vmMiB":(state!="unverified").then_some(vm_mib),
        "dashboardTreeMiB":dashboard_mib,"agentTreesMiB":agent_mib,"nativeMiB":native_mib,
        "attributedMiB":complete.then_some(total),"measuredMiB":total,"pidCount":seen.len(),"complete":complete}),
    )
}

#[test]
fn nested_roots_count_once() {
    let tree = HashMap::from([(1, vec![2, 3]), (3, vec![4])]);
    let mut seen = HashSet::new();
    assert_eq!(descendants(&[3, 3, 0], &tree, &mut seen).len(), 2);
    assert_eq!(descendants(&[1, 2], &tree, &mut seen).len(), 2);
    assert_eq!(seen.len(), 4);
}
