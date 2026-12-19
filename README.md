<p align="center"><img src="ui/bough.svg" width="86" alt="Bough"></p>

# Bough

**One Grove per project. Different service versions, running side by side.**

Your storefront depends on PostgreSQL 16. Your analytics app needs PostgreSQL 17. With Bough, each project keeps its own `grove.yaml`, service network, ports and persistent volumes. Run both at once, then stop either project independently. Each project can live in a different repository.

| Project | Grove | Service | Connect locally | Persistent volume |
| --- | --- | --- | --- | --- |
| [Storefront](examples/storefront/grove.yaml) | `storefront` | PostgreSQL 16 | `127.0.0.1:5416` | `storefront_pgdata` |
| [Analytics](examples/analytics/grove.yaml) | `analytics` | PostgreSQL 17 | `127.0.0.1:5417` | `analytics_pgdata` |

Bough is a Rust CLI and local dashboard for trusted development projects. Choose Linux images in Groves for per-project versions. For lightweight sessions, use installed native databases without starting a Linux VM. Git worktrees and coding agents are optional. Keep your production deployment workflow.

[Install](#install) · [Run two projects](#run-two-projects) · [Full guide](GUIDE.md) · [Benchmarks](bench/README.md)

## Install

All installers use prebuilt binaries with the dashboard included. No Rust toolchain is required. Choose the command for your platform or [download a release](https://github.com/Vs153698/bough/releases/latest) and verify its SHA-256 checksum.

### macOS · Apple silicon and Intel

```sh
brew install vs153698/tap/bough
```

The [Homebrew tap](https://github.com/Vs153698/homebrew-tap) supports macOS 12 and later. Run `brew upgrade vs153698/tap/bough` to update. Homebrew may prompt for trust. If you installed manually before, check `which -a bough` for older copies.

### Linux · x86_64 and ARM64

```sh
curl -fsSL https://raw.githubusercontent.com/Vs153698/bough/main/install.sh | sh
```

The [Unix installer](install.sh) uses curl, tar and a SHA-256 utility. It writes to `~/.local/bin`. Add that directory to PATH if needed. Linux binaries target glibc. The installer also works on macOS without Homebrew.

### Windows · x64 PowerShell

```powershell
irm https://raw.githubusercontent.com/Vs153698/bough/main/install.ps1 | iex
```

The [PowerShell installer](install.ps1) adds Bough to your user PATH. The dashboard and storage scanner run on Windows. **Running services requires WSL** with the Linux Bough binary in the default distribution. Run the Linux install command inside WSL and check `wsl.exe --exec bough --version` in PowerShell. If WSL cannot find it, install the binary in a directory on the WSL noninteractive PATH, such as `/usr/local/bin`. Use Linux project paths inside WSL.

### Open the dashboard

```sh
bough --version
bough ui
```

Open [127.0.0.1:7411](http://127.0.0.1:7411/) to manage your Groves. Installing Bough does not install database servers, coding agents, Colima or WSL. The [installer tests](https://github.com/Vs153698/bough/actions/workflows/install-test.yml) check installation and CLI startup on each platform.

## Run two projects

For image-based Groves, set up Colima on macOS or containerd and nerdctl on Linux or WSL. On macOS, run `bough vm start balanced` once to initialize the shared VM. This can download a VM and images.

Save each example as `grove.yaml` in its own project. In each folder, set `LOCAL_DB_PASSWORD` to a different local password in an untracked `.env` file. Bough resolves the variable from the file next to the manifest.

**Storefront** · `storefront/grove.yaml`

```yaml
name: storefront
services:
  db:
    image: postgres:16-alpine
    memory: 256
    ports: ["5416:5432"]
    volume: pgdata:/var/lib/postgresql/data
    environment:
      POSTGRES_PASSWORD: "${LOCAL_DB_PASSWORD}"
```

**Analytics** · `analytics/grove.yaml`

```yaml
name: analytics
services:
  db:
    image: postgres:17-alpine
    memory: 256
    ports: ["5417:5432"]
    volume: pgdata:/var/lib/postgresql/data
    environment:
      POSTGRES_PASSWORD: "${LOCAL_DB_PASSWORD}"
```

From the parent folder, run the following commands in a macOS, Linux or WSL shell.

```sh
bough check storefront/grove.yaml
bough check analytics/grove.yaml
bough up storefront/grove.yaml
bough up analytics/grove.yaml
```

Point each app at its own localhost port. Both services can use the internal port 5432. Give each Grove a unique name across your machine and each published port a distinct number.

```sh
bough grove storefront stop
bough grove storefront start
```

Analytics stays running during both commands. Data persists across stops. To upgrade a database major version, use a new volume and a verified migration. Changing an existing image tag does not migrate its data.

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

## VM profiles

On macOS, use one shared VM across Groves. Choose a profile when starting a stopped VM. Stop it only when all projects have finished.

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

Build from source with Git and Rust 1.89 or newer.

```sh
git clone https://github.com/Vs153698/bough.git
cd bough
cargo build --locked --release
./target/release/bough ui
```

macOS on Apple silicon is the primary tested platform. Linux and Windows installers have passed CLI smoke tests. Linux image support requires containerd and nerdctl. Windows service management requires the Linux Bough binary inside WSL.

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
