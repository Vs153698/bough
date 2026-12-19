<p align="center"><img src="ui/bough.svg" width="86" alt="Bough"></p>

# Bough

**Local development environments for small laptops and parallel coding agents.**

Run two branches of the same app with separate databases, ports and working directories. Bough uses installed native tools where possible, so a PostgreSQL or Redis session on macOS can run without a Linux VM. When a project needs Linux images, a shared Colima profile runs them in a named environment called a **Grove**.

Bough is an early-stage Rust CLI and local dashboard for trusted development projects. Keep your production deployment workflow. Docker API compatibility and arbitrary Compose features are outside the scope of the native runtime.

[Setup guide](GUIDE.md) · [Agent workspaces](GUIDE.md#agent-workspaces) · [Grove configuration](GUIDE.md#project-setup) · [Benchmark methodology](bench/README.md)

## Install on macOS

With [Homebrew](https://brew.sh/) installed, run this single command on Apple silicon or Intel Macs running macOS 12 or later.

```sh
brew install vs153698/tap/bough
```

The [Bough tap](https://github.com/Vs153698/homebrew-tap) installs a prebuilt universal binary with the dashboard included. You don't need Rust, Cargo or a separate frontend build. Homebrew may ask you to confirm trust in the formula.

Launch the dashboard with `bough ui`, then open [127.0.0.1:7411](http://127.0.0.1:7411/) if your browser doesn't open automatically. Use `bough --version` to check the installed version.

```sh
brew upgrade vs153698/tap/bough
```

PostgreSQL, Redis, agent CLIs and the Linux VM are optional and installed separately. No VM starts during installation. If you previously installed Bough manually, use `which -a bough` to check for an older executable earlier on your PATH.

## Build from source (optional)

Start with Git and Rust 1.89 or newer. These commands target macOS.

```sh
git clone https://github.com/Vs153698/bough.git
cd bough
cargo build --locked --release
./target/release/bough ui
```

Open [the dashboard](http://127.0.0.1:7411/) if your browser doesn't open automatically. The dashboard runs locally. Closing the tab leaves the server running. Use **Runtime → Quit dashboard** to shut it down.

To use the CLI from other projects, install your build on your PATH.

```sh
mkdir -p "$HOME/.local/bin"
install -m 755 target/release/bough "$HOME/.local/bin/bough"
export PATH="$HOME/.local/bin:$PATH"
bough --help
```

Add the export to your shell profile to keep it across terminals. The dashboard assets are embedded in the binary. No Node.js package manager or frontend build is required.

## Try a native session

From a project directory, inspect dependencies before starting anything.

```sh
bough plan
BOUGH_VM=off bough exec --name api --postgres --redis -- sh
```

This example requires local PostgreSQL and Redis binaries. Bough provides private connection URLs to the child shell. With the client tools installed, try the following inside it.

```sh
psql "$DATABASE_URL" -c 'select current_database()'
redis-cli --no-auth-warning -u "$REDIS_URL" ping
exit
```

Databases start on first connection. Exiting the foreground command stops its managed services and keeps their data. Run the same command again to resume.

## Run two agents side by side

Start each command in a separate terminal from the same Git repository with at least one commit. Use your own installed agent CLIs, or replace either command after `--` with `sh`.

```sh
# Terminal 1
BOUGH_VM=off bough agent backend --postgres --redis -- codex

# Terminal 2
BOUGH_VM=off bough agent frontend --redis -- claude
```

Each agent gets a worktree, branch, suggested application port and private service data. Run `bough list` to locate worktrees. New worktrees start from committed files. Bough never merges or prunes your edits automatically.

## Linux images and Groves

Install Colima separately if you need Linux images on macOS. Check available memory before starting a VM. The following example can download a VM and images.

```sh
bough vm start balanced
bough init           # only if grove.yaml does not exist
bough check          # review the generated file and port mappings
bough up
```

A Grove groups services on a project network. The starter and [configuration guide](GUIDE.md#project-setup) describe the supported YAML fields. The Linux VM is shared across projects. Stop it with `bough vm stop` only after checking that all projects and jobs are finished.

| Mode | When to use it |
| --- | --- |
| Native | Local PostgreSQL, Redis, Grafana or Prometheus with compatible installed binaries |
| Eco, 1 GiB | Small Linux workloads with limited concurrency |
| Balanced, 1.5 GiB | Starting point for a new Linux profile |
| Standard, 2 GiB | Workloads that need more memory |

Profiles specify VM limits. Actual memory varies. An undersized VM can fail builds or terminate services. `BOUGH_VM=off` blocks Bough VM startup for that command. It leaves existing VMs running.

## Resource use and sleep

Open **Resources** or run `bough stats`. The Mac panel separates system memory pressure from Bough's attributed process footprint. It counts verified host processes once and shows guest workloads separately. A browser tab contributes to system usage.

Keep awake is the default. For private databases without scheduled work, opt in with `--idle 300`. Open clients and failed safety checks prevent idle shutdown. Use `--keep-awake` to override an idle setting. Linux workloads and monitoring services stay awake until explicitly stopped or their owning session exits.

See the [native benchmark](bench/README.md) for a reproducible two-worker test and its limitations. Real coding agents, large datasets and browser tabs can have much higher memory requirements.

## Data and safety

- Worktrees and private databases persist under `~/.devnap` for compatibility. Set `DEVNAP_HOME` before first use to select another directory outside the project.
- Sessions share your OS account and permissions. Use trusted code only. Keep credentials and data directories out of Git.
- Existing Docker volumes are never imported automatically. Verify a fresh backup, isolated restore and rollback before any migration. See [Recovery](GUIDE.md#recovery).
- **Storage** previews recognized cache and log locations. Review each candidate before requesting cleanup.

## Development

macOS on Apple silicon is the primary tested platform. Linux and Windows builds have been compile-checked. Linux image support requires containerd and nerdctl. Windows service management requires the Linux Bough binary inside WSL.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release
python3 -B -m unittest discover -s tests -v
```

The integration suite uses temporary repositories. Some tests need installed native database tools. Docker and Colima tests require explicit opt-in. See the [test guide](GUIDE.md#dashboard-test-coverage).

Service marks use [Simple Icons v14](https://github.com/simple-icons/simple-icons/tree/14.0.0) paths. Brand names and marks belong to their respective owners.


## License

Bough is released under the [MIT License](LICENSE). Third-party components and service marks retain their respective terms.
