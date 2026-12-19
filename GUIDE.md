# Bough

## Local documentation

Open [Docs](http://127.0.0.1:7411/#docs) from the dashboard. Search the local guides with **/** or follow [Connect any framework](http://127.0.0.1:7411/#docs/any) to run a command from your project's existing toolchain. Example commands assume POSIX shell syntax and project-specific dependencies.

On macOS the Linux profile runs under Colima. Linux requires a user-accessible nerdctl and containerd setup with working networking. Bough uses the bough namespace. On Windows, the Windows dashboard and disk scanner run natively. Workload commands require the Linux Bough binary on PATH inside the default WSL distribution. Use Linux paths there. A graphical Linux terminal is optional for dashboard agent launch. CLI sessions work from a terminal.

## Resource controls

New Linux services support optional `cpus` and `eco` in grove.yaml. A CPU cap limits how much compute a service may use. A low hard memory ceiling can cause termination under load. The dashboard Low power preset selects 0.5 CPU. Set the equivalent values explicitly in the file.

```yaml
name: metrics-demo
services:
  charts:
    image: grafana/grafana:latest
    cpus: 0.5
    memory: 224
    eco: true
    ports: ["3100:3000"]
    volume: charts:/var/lib/grafana
```

Eco adds service-specific Go settings for recognized Grafana, Prometheus, MinIO and Mailpit images. Explicit environment values take precedence. Grafana update checks, analytics and plugin preinstallation are disabled in this preset. Use additional memory for large dashboards. The settings are applied on creation. They do not reconfigure existing services. Automatic stop timers and TCP-only freezing are disabled to protect background work.

Open **Groves → Logs** for recent output. Search, filter by inferred severity, pause polling or download the filtered lines. Keep private information out of shared log files.

## Local storage

**Storage → Scan disk** checks recognized caches and logs under the current home directory. `bough disk` and `bough disk --deep` output read-only JSON. Quick mode caps view-only folders at 2,048 entries. Detailed mode raises that to 100,000. Candidate roots always have a 100,000 entry cap. Sizes are logical and can include sparse files. This is a targeted inventory, not a complete operating-system disk accounting.

Only matching files with a modification age of at least 30 days qualify. Close the affected applications before selecting groups. Bough checks metadata again and sends confirmed items to the operating system Trash or Recycle Bin. It never empties Trash. Caches can cost time and bandwidth to rebuild. Diagnostic logs can be useful later. Project files, database volumes, emulator disks and snapshots are outside the removal list.

## Project setup

Run these commands from any project on this Mac. If it already has a `grove.yaml`, skip the first command.

```sh
bough init
bough check
bough up
bough ui
```

Edit the starter before setup. Choose a unique Grove name per project and separate host ports for simultaneous copies. From the dashboard use **Add Grove → Load grove.yaml** and paste the absolute path. For a single package use **Library → Versions**. Linux tags are suggestions, and the registry resolves the reference on creation. A custom tag or digest is supported. Native Homebrew installation uses its configured formula.

```yaml
name: bookstore
services:
  db:
    image: postgres:16-alpine
    memory: 384
    ports: ["5544:5432"]
    volume: pgdata:/var/lib/postgresql/data
    environment:
      POSTGRES_PASSWORD: ${LOCAL_DB_PASSWORD}
  cache:
    image: redis:7-alpine
    memory: 128
    ports: ["6381:6379"]
    volume: cache:/data
    command: [redis-server, --appendonly, "yes"]
```

Set `LOCAL_DB_PASSWORD` in the adjacent untracked `.env` for this example. Values use one line per key. Substitution accepts whole variable references in environment entries only. Use trusted projects. The runtime receives the resolved values. Each service requires an image and memory in MiB. Ports are localhost TCP mappings. A volume uses a project-scoped name and a directory in the service. Optional `postgres_init` mounts a project subdirectory read-only for first database initialization. Commands are lists of individual arguments.

`bough check` validates local configuration without pulling images. `bough up` starts the dedicated VM if needed, creates missing services and resumes stopped ones. It checks image references, host ports and volume names before reusing a service. It does not reconcile other configuration changes, remove unlisted services or wait for app readiness. A failed setup can leave earlier services in place. Review the error and rerun after correcting it. Use `bough grove bookstore stop` to stop this example. Keep production Compose files unchanged.

Bough retains the existing `~/.devnap` storage, Colima profile, branch names and environment variables for compatibility. The existing installation also accepts the earlier `devnap` command.

## Agent workspaces

Run two trusted coding agents in parallel on a Mac. Each gets a Git worktree, a branch, a suggested app port and optional local PostgreSQL and Redis instances. CLI sessions run without a permanent daemon. The optional dashboard keeps a loopback server open until you quit it.

## Automatic setup for coding agents

From a Git repo, run `bough codex backend` and `bough claude frontend` in separate terminals. Each new worktree sees the committed project files. Reusing a name resumes its existing worktree. For another coding tool use `bough agent name --auto -- tool`. Pass tool arguments after `--`. Agents inherit local connection URLs, subject to their own environment filters.

For an agent already editing a checkout, or for a project without Git, use these commands.

```sh
bough plan
bough exec --name api -- npm test
bough exec --name worker --redis -- python3 worker.py
bough exec --install --postgres -- npm test
```

Exec preserves current files and isolates service data by folder and name. Concurrent commands need distinct names. It does not create another checkout. The agent and exec launchers set DEVNAP_SERVICES, HOST, PORT, TMPDIR and applicable DATABASE_URL, REDIS_URL, GRAFANA_URL and PROMETHEUS_URL. Each launcher owns its native services until the foreground command exits. PostgreSQL and Redis wait for the first connection. Monitoring services start immediately when selected.

Detection looks for an explicit `.devnap.json` such as `{"services":["postgres","redis"]}`, then grove.yaml or a conventional Compose file in the root or infra folder, then selected Node and Python clients in package.json and requirements.txt. The plan reports unsupported Compose entries as manual. Simple PostgreSQL and Redis image declarations can select an installed matching major. Custom commands, volumes, environment and complex tags require manual review. Choose explicit service flags to narrow the selection, `--manual` for no detection, or `--auto` to combine detection with flags. Missing programs are reported. Use `--install` to opt into Homebrew installs. Agents can launch with missing tools, while exec fails when a selected dependency is missing.

The Bough skill in `skills/devnap` can be copied into ~/.agents/skills and ~/.claude/skills. It provides guidance when an agent selects it. It installs no background process, changes no Docker aliases, and cannot guarantee that a model always chooses Bough. The explicit launch commands work independently of skill selection.

## Resource monitoring and migration

Open **Resources** to see up to 60 samples retained in the browser tab. The tab requests measurements every 5, 15 or 30 seconds while visible, skipping overlapping requests. Only Bough workloads are sampled. Filter by Grove, agent, Linux, or native service. An agent row includes its child processes. Dashboard native services have separate rows. The CLI `bough stats` reads agent trees and container engines, without the dashboard's own native service handles.

CPU uses 100% per core. Memory combines process RSS with engine-reported usage. These estimates can double-count shared pages and exclude VM, browser and dashboard overhead. The separate Mac panel shows whole-system estimates and a PID-deduplicated Bough footprint. Browser memory belongs to the Mac estimate. Linux workload rows are already inside the VM. See [measurement notes](bench/README.md).

Run `bough doctor` for an inventory. A successful engine check does not certify Docker compatibility. Verify each app, including Linux architecture, Compose options, Docker socket dependencies, network and storage. Back up, restore and validate state before uninstalling Docker Desktop. Bough never imports the old data automatically. Use `bough ctl` for nerdctl commands including ps, logs, exec, pull, volume and network. Stop the shared VM when no sessions need it.

## Groves

The dashboard opens on Groves. Each Grove groups Linux services by app, with a private network and independent service storage. Choose **Add Grove** to create a project or **Add service** on an existing Grove. Use distinct host ports. Each service needs its own persistent data path to survive removal. A Grove is not an OS security boundary. Native tools are separate. Use `bough grove NAME start` or `bough grove NAME stop` while the VM is running. Stopping a Grove interrupts clients.

Agents lists sessions launched through Bough, including commands started in a terminal. It shows tool, worktree, port, private dependencies and live process-tree usage. Resume reopens a worktree, without recovering chat history. An independent agent process outside Bough is not tracked.

## Dashboard

Run `bough ui` to open [Bough on this Mac](http://127.0.0.1:7411). Use `bough ui 7500 --no-open` to pick another port. Run one server at a time. Close the server with **Runtime → Quit dashboard** or Ctrl+C in the launching terminal. Closing the browser tab alone leaves it running.

- **Library** installs native Homebrew formulae on request or prepares Linux containers. Native software is installed once for this Mac. Existing binaries are reused, so their versions can differ from production.
- **Groves** shows available native programs and dashboard-created containers. Start, stop, view logs, or copy connection details. Native dashboard databases have their own persistent data and local credentials. They are separate from both agent databases and databases already running under Homebrew or Docker.
- **Agents** opens a Terminal window in a new or existing Git worktree. Select the original repo by absolute path and choose Codex, Claude Code, or your shell. Quit each agent in its terminal.
- **Runtime** controls the shared Colima VM. The dashboard does not prune or stop unrelated containers. Stop Colima separately after all clients are done.

### Grafana and Prometheus

Install both from Library and start them in Groves. Grafana listens on 127.0.0.1 port 3000 by default. Find the initial admin password under **Connection**. Only the initial credential is stored here. If you change it in Grafana, use the new password on subsequent visits.

Prometheus listens on 127.0.0.1 port 9090 by default and scrapes itself every 30 seconds. To connect the two, add a Prometheus data source in Grafana pointing to `http://127.0.0.1:9090`. To scrape other targets, place your own `prometheus.yml` in `~/.devnap/dashboard/prometheus/` and restart Prometheus. The default 24-hour and 256 MB retention settings target stored blocks. The write-ahead log and active samples take additional space. Both monitoring services stay up until stopped to avoid gaps in collection.

### Image support and storage

Choose **Add Grove → Custom image** for an arbitrary registry reference, including a tag or digest. Prefer Linux ARM64 builds on Apple silicon. Image support depends on the runtime, architecture, registry credentials and entrypoint. You can keep **Start after adding** unchecked to prepare a stopped container. If the runtime times out, refresh Groves and check the existing entry before trying again.

The form supports one localhost TCP port mapping, a configurable CPU limit (0.1–2 cores), a configurable memory limit, one named data volume, environment variables and arguments. Each command argument goes on a separate line. The runtime sees these values and they can appear in process listings. Use development values only. Use the CLI for extra ports, devices, mounts, build steps and more complex Compose networks. A service's web page may take a while to become ready after process startup.

Separate containers share cached image layers within a runtime. Pulling the same image into both engines duplicates storage. Removing a stopped container discards its writable layer. Images and named volumes remain. Native data, passwords, and logs live under `~/.devnap/dashboard`. Back up important data before removing anything. Installing packages or creating a VM can take significant space. No automatic cleanup touches other projects.

The dashboard embeds its CSS, JavaScript and [Simple Icons v14](https://github.com/simple-icons/simple-icons/tree/14.0.0) paths. Brand names and marks belong to their owners. All requests stay on the local machine except package or image downloads and network activity of installed tools. Run only trusted workloads. Other programs running as your account can access the dashboard.

## Quick start

In two terminals, start from the same Git repository with at least one commit.

```sh
# Terminal 1
bough agent backend --postgres --redis -- codex

# Terminal 2
bough agent frontend -- claude

# In the original checkout
bough list
git diff HEAD...devnap/backend
```

Either command can run any foreground CLI. Omit the command to open your shell. You can run two instances of the same tool. Only request services the project needs. Try a database smoke test from a Git repo with the clients installed.

```sh
bough agent demo --postgres --redis --idle 30
psql "$DATABASE_URL" -c 'select current_database()'
redis-cli --no-auth-warning -u "$REDIS_URL" ping
exit
```

- A new name starts from the current committed HEAD. Uncommitted edits, ignored files, .env files and installed dependencies are left in the original checkout. Install dependencies inside each worktree as needed.
- Reuse a name with the same options to resume files and data. Session ports can change. A second concurrent launch of the same name in a repo is refused.
- Ask the agent to stay on branch `devnap/NAME`, respect the session environment, use local data only and commit its work there. Inspect uncommitted edits with `git -C WORKTREE_PATH status`. Review commits before merging in the original checkout. Bough never merges automatically.
- Exit the agent or shell normally. The launcher stops managed databases. Stop any standalone servers the agent started separately. Force-killing the launcher can leave processes behind.
- Worktrees and data persist below `~/.devnap/<repo-key>/<name>/`. Set `DEVNAP_HOME` to choose a different storage root before first use. Keep the root outside the repo. Use `du -sh ~/.devnap/*/*` to review disk usage. No automatic pruning. Use `git worktree remove WORKTREE_PATH` only after saving commits and checking for ignored files worth keeping. The branch and database files remain. Pick a fresh name if you manually removed the checkout.

## What is separate

| Variable | Value |
| --- | --- |
| DEVNAP_AGENT, DEVNAP_PROJECT | Session name and repository-specific Compose name |
| PORT, HOST | Suggested app port and 127.0.0.1 |
| TMPDIR | Session-specific temporary directory |
| DATABASE_URL | Local PostgreSQL connection string with --postgres |
| REDIS_URL | Local Redis connection string with --redis |

Configure the application to read these values. A hardcoded port can still collide. Another program can take a suggested port before the app binds it. Bough clears inherited DATABASE_URL and REDIS_URL, but other environment variables, the macOS user, home directory, Git history, network, tool caches and permissions are shared. Check any .env loaders or agent environment filters. Avoid production credentials. **This is workspace separation for trusted code, not a security sandbox.** No overall CPU or RAM cap applies to native agents or builds.

## Database lifecycle

Installed native binaries are shared. PostgreSQL requires matching initdb and postgres on PATH. Redis requires redis-server. Test clients are psql and redis-cli. Keep PostgreSQL on the same major version for an existing cluster. Bough does not import Docker volumes.

The first PostgreSQL connection initializes an empty cluster. Servers start only on a connection to the session's loopback proxy. Each uses a private Unix socket and a generated password. Redis uses AOF persistence, a 64 MiB dataset setting and no eviction. PostgreSQL uses 16 MiB of shared buffers and 20 connections. These settings do not cap process memory. Minimize connection pool sizes on a small laptop.

Keep awake is the default. Use `--idle 300` only for unscheduled private databases. Bough checks activity and persistence before sleeping. Unknown status vetoes sleep. Use `--keep-awake` to override an idle setting. Open pools keep it awake. The next connection restarts it. A small forwarding thread pair runs per connection. Logs are in the database directory in latest.log and reset on startup. Credentials live outside the checkout. Treat session URLs as private.

## Optional Linux mode

Native mode does not interpret Dockerfiles. For a Linux build, the CLI forwards explicit commands to a dedicated [Colima](https://github.com/abiosoft/colima) profile using [containerd and nerdctl](https://github.com/containerd/nerdctl). This path requires Colima, disk for the VM and images, and BuildKit for builds. It is independent of Docker Desktop. Leave production Dockerfiles unchanged.

```sh
# Only after making room for the VM
brew install colima
bough vm start
bough agent linux-test
bough build -t "$DEVNAP_PROJECT" -f Dockerfile .
bough run --rm -p "127.0.0.1:$PORT:8080" "$DEVNAP_PROJECT"
# Or use a compatible Compose file in the agent shell
bough compose up -d
bough compose down
exit
# Stop only when all sessions are finished with Linux mode
bough vm stop
```

New Colima profiles request two CPUs, 1.5 GiB and a 12 GiB data disk. Existing profiles retain their settings. Choose eco (1 GiB), balanced (1.5 GiB) or standard (2 GiB) when explicitly starting a stopped VM. It stays on until stopped. Agents share images, the network and host port bindings. Compose commands supply a project name per session. Avoid hardcoded container names, shared external volumes and fixed ports. Check Compose support and environment forwarding for your project. Native database URLs use the Mac's loopback address and are intended for native applications. The Linux smoke test builds and runs an Alpine image and starts and removes a Compose stack. Run `sh tests/linux-smoke.sh` from the repository root with the VM running.

## Build and verify

Use Git and a current stable Rust toolchain to compile. macOS is the tested host. Linux and Windows targets have been compile-checked. The installed binary does not require Python or Rust at runtime.

```sh
cargo build --locked --release
mkdir -p ~/.local/bin
install -m 755 target/release/bough ~/.local/bin/bough
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
/usr/bin/python3 -m unittest discover -s tests -v
```

The integration tests use temporary Git repos, real native database binaries when available, and CLI version checks only. They do not submit prompts. The printed memory values sum RSS from ps and can count shared pages more than once. Timing depends on disk pressure, repo size, hooks and caches.

## Dashboard test coverage

The Python suite checks Redis and exercises the monitoring install and launch settings using temporary stand-ins. It does not install Homebrew software. For an opt-in container test with an existing cached axllent/mailpit:latest image, set `DEVNAP_TEST_DOCKER=1` to create, list and remove a stopped container. Set it to `run` to also start the server, query HTTP, stop it and restart it. Docker Desktop must be able to launch new containers for that last test.

Set `DEVNAP_TEST_COLIMA=1` to opt into the BusyBox HTTP and metrics test against an active Bough VM.

## Native-first sessions

Run `bough ui` from Terminal. In a trusted Git repository use `BOUGH_VM=off bough agent api --postgres --redis -- codex` or `BOUGH_VM=off bough agent web --redis -- claude`. Each session has private data. Keep worktrees and data for resumption. The foreground command owns the session lifetime. Closing it or explicitly stopping a service can disconnect clients.

Use `bough plan` before automatic detection. Native sessions never start a VM. Linux image manifests use `bough up` and can boot an existing local profile after validation. BOUGH_VM=off prevents Bough startup requests in that process. It does not stop an existing VM. Shutdown remains explicit because Linux jobs cannot be inferred from network silence.

## Recovery

Run `python3 tools/restore_check.py PATH_TO_SNAPSHOT` for a Bough migration snapshot with SHA256SUMS. This reconstructs files privately and checks hashes and SQLite integrity. Never point native tools at Linux data directories. Require a fresh consistent backup, matching engine versions, separate candidate storage and ports, application read checks and an independently verified rollback before cutover. Keep originals untouched. Freeze writes during validation and reconcile any later writes before switching back. The checker never authorizes migration.
