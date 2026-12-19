// Loaded only when Docs is opened. The dashboard supplies esc(), icon() and notify().
const topics = [];
function topic(id, group, title, intro, ...steps) {
  topics.push({ id, group, title, intro, steps });
}
const setup = "Getting started";
const work = "Daily use";
const stacks = "Frameworks";
topic(
  "start",
  setup,
  "Your first local project",
  "Run your application locally and let Bough manage the services it needs. Start in your project folder with its language runtime and dependencies installed.",
  [
    "1. Check the project",
    "Open Terminal at the project root. The plan lists recognized native services, missing tools and entries that need manual setup. It does not install anything.",
    "bough plan",
  ],
  [
    "2. Choose how to run",
    "For a quick test with a private database, open a session below. Bough uses the installed PostgreSQL tools. If they are missing, use Library → Install or add --install to allow Homebrew installation.",
    "bough exec --name demo --postgres -- sh",
  ],
  [
    "3. Verify the connection",
    "Inside that shell, run this read-only query with the psql client. Start your app from the same shell so it inherits DATABASE_URL. Use the framework guides for launch examples.",
    'psql "$DATABASE_URL" -c "SELECT 1"',
  ],
  [
    "4. Finish the session",
    "Stop the app with Control-C and exit the session shell. The private service stops. Use the same project and session name to reuse the data.",
    "exit",
  ],
  [
    "Need a specific version or shared services?",
    "Use a Grove for pinned images and fixed localhost ports. Use the CLI session above for private per-task data. Each has its own storage.",
    null,
    "grove",
  ],
);
topic(
  "grove",
  setup,
  "Create a Grove",
  "A Grove is a named collection of Linux services for one project. On macOS it uses a shared Colima VM. See the platform guide for Linux and Windows. Choose a unique name and free host ports for every concurrent environment.",
  [
    "Start from the dashboard",
    "Choose Add Grove, enter a project name and select the first package. Pick a version and review its ports, memory and storage. Add more packages from the Grove card. For an existing file, choose Load grove.yaml and paste its absolute path.",
  ],
  [
    "Start from Terminal",
    "In a new project, create a starter file. Skip this command if grove.yaml already exists. Bough will refuse to overwrite it.",
    "bough init",
  ],
  [
    "Configure the services",
    "Replace the starter with the example below. Set LOCAL_DB_PASSWORD in the adjacent, untracked .env file. Use a private development value. The example publishes PostgreSQL on 5544 and Redis on 6381.",
    [
      "name: bookstore",
      "services:",
      "  db:",
      "    image: postgres:16-alpine",
      "    memory: 384",
      '    ports: ["5544:5432"]',
      "    volume: pgdata:/var/lib/postgresql/data",
      "    environment:",
      "      POSTGRES_PASSWORD: ${LOCAL_DB_PASSWORD}",
      "  cache:",
      "    image: redis:7-alpine",
      "    memory: 128",
      '    ports: ["6381:6379"]',
      "    volume: cache:/data",
      '    command: [redis-server, --appendonly, "yes"]',
    ].join("\n"),
    "fields",
  ],
  [
    "Preview and launch",
    "Check validates the file and compares local records. Up starts the VM if needed, creates missing services and resumes stopped ones. Wait for the database to accept connections before running migrations.",
    "bough check\nbough up",
  ],
  [
    "Connect your app",
    "Run the app normally on the host. Use host 127.0.0.1, port 5544, database postgres, user postgres and your local password. Redis uses redis://127.0.0.1:6381. A Grove does not inject variables into your shell.",
  ],
  [
    "Stop this project",
    "Stopping disconnects clients and keeps named volumes. Run bough up in the project folder to resume.",
    "bough grove bookstore stop",
  ],
);
topic(
  "fields",
  setup,
  "grove.yaml reference",
  "The file describes local services. Give it a top-level name and a services mapping. Each service key must be unique. Names use up to 50 letters, digits, underscores or dashes and begin with a letter or digit.",
  [
    "image and memory",
    "Both are required. Set an image tag or digest and a memory limit of 32–8192 MiB per service. New services default to one CPU. Set cpus from 0.1 to 2. Use eco: true for supported runtime tuning. Keep the total workload within the VM budget.",
    "image: redis:7-alpine\nmemory: 128",
  ],
  [
    "ports",
    "Each string maps a Mac TCP port to a service port on 127.0.0.1. Separate projects need distinct host ports. Omit the field to leave the service unpublished.",
    'ports: ["8025:8025", "1025:1025"]',
  ],
  [
    "volume and postgres_init",
    "Use one named volume per service. Bough prefixes it with the Grove name. For PostgreSQL, an optional existing project subfolder can provide first-run initialization scripts. It is mounted read-only.",
    "volume: pgdata:/var/lib/postgresql/data\npostgres_init: infra/postgres/init",
  ],
  [
    "environment and command",
    "Use strings. A whole variable reference reads one key from the project .env file. Shell expansion and inline interpolation are unsupported. Commands are argument lists. Use trusted images and keep secrets out of version control.",
    'environment:\n  APP_MODE: "development"\n  APP_PASSWORD: ${LOCAL_PASSWORD}\ncommand: ["server", "--port", "8080"]',
  ],
  [
    "Changing an existing Grove",
    "Setup checks image references, published host ports and volume names. It refuses conflicts and keeps existing settings. Editing memory, variables, command or the internal port does not update a running service. For a changed setup, use a separate Grove and ports, then migrate and verify data before retiring the old one.",
  ],
  [
    "Compose compatibility",
    "This file has its own schema. Unsupported fields such as build, depends_on and healthcheck fail validation. Keep production Dockerfiles and Compose files separate.",
    null,
    "linux",
  ],
);
topic(
  "any",
  setup,
  "Connect any framework",
  "Bough launches a foreground command. Any language, framework or build tool can use it if the application accepts environment variables or connects to localhost. Bough does not install your application dependencies.",
  [
    "Check what is detected",
    "Bough checks .devnap.json first, then a Grove or Compose file in the root or infra directory. Otherwise it checks selected clients in package.json and requirements.txt. It recognizes service types, without importing the full configuration.",
    "bough plan",
  ],
  [
    "Choose services explicitly",
    "Use --postgres, --redis, --grafana or --prometheus before the double dash. An explicit list disables inference unless you add --auto. Run your normal command inside this shell, or replace sh with the command.",
    "bough exec --name app --postgres --redis -- sh",
  ],
  [
    "Map the environment",
    "Read HOST and PORT for your server, DATABASE_URL for PostgreSQL and REDIS_URL for Redis. Monitoring flags supply GRAFANA_URL and PROMETHEUS_URL. A fixed .env value can override a session. Never expose database URLs to browser or mobile clients.",
  ],
  [
    "Verify without printing passwords",
    "Run these commands in the session shell with the corresponding clients installed. Look for 1 and PONG.",
    'psql "$DATABASE_URL" -c "SELECT 1"\nredis-cli --no-auth-warning -u "$REDIS_URL" ping',
  ],
  [
    "Use fixed ports instead",
    "If your framework only accepts separate connection fields, create a Grove. Set the database host, published port, database, user and password in the application. Start it normally. Bough exec clears inherited database URLs.",
    null,
    "grove",
  ],
);
topic(
  "platforms",
  setup,
  "macOS, Linux and Windows",
  "Use the native Bough binary for your operating system. The dashboard listens on this computer at 127.0.0.1. Build from source with Rust and Cargo in the Bough source folder.",
  [
    "Build and open",
    "Run the commands below. On Windows use target\\release\\bough.exe ui. To use the shorter commands in the other guides, place the binary on PATH.",
    "cargo build --locked --release\n./target/release/bough ui",
  ],
  [
    "macOS",
    "For native session databases, install PostgreSQL and Redis with Homebrew. For Linux workloads, install Colima from Runtime and start the Bough VM. The profile is shared by your Groves.",
  ],
  [
    "Linux",
    "Install your native tools with your distribution's package manager. Make nerdctl and containerd available to your user, with networking configured. Bough uses the bough namespace. The system manages the runtime. VM start and stop are macOS actions.",
    "nerdctl --namespace bough info",
  ],
  [
    "Windows",
    "The Windows executable runs Storage locally. Install the Linux build of Bough on PATH in the default WSL distribution for development services. Configure the same tools as Linux and use WSL paths for project files. If a graphical terminal is unavailable, launch agents from a WSL terminal.",
    "wsl.exe --exec bough --help",
  ],
  [
    "Framework guides",
    "The examples use a POSIX shell. On Windows, run those examples inside WSL. Use a free host port for each service and confirm the client can reach it from the intended environment.",
  ],
);
topic(
  "storage",
  work,
  "Review disk space",
  "Storage scans selected cache folders in your own user account. It never performs a full system cleanup. Hidden files qualify only when they match a recognized cache layout.",
  [
    "Preview",
    "Choose Storage → Scan disk. The scan checks known package downloads and build caches at least 30 days old. It skips links and checks up to 100,000 entries per cache. Quick scans stop at 2,048 entries per view-only folder. Select Detailed inventory or run bough disk --deep to raise that limit to 100,000. Folder sizes are estimates. The command below produces a read-only JSON report with local paths.",
    "bough disk",
  ],
  [
    "Review categories",
    "Expand a folder for examples of the largest eligible files. System Data on macOS includes many categories that cannot be safely classified by file age. Recognized old simulator and Gradle logs, Xcode module files, package metadata and selected app web cache entries can be moved to Trash. Whole emulator disks, snapshots, databases, backups and project folders stay protected.",
  ],
  [
    "Move to Trash",
    "Close affected apps, emulators and builds. Keep diagnostic logs if you still need them. Select the specific cache categories you want to clear and review the size. Confirm to move matching files to Trash or the Recycle Bin. A preview expires after ten minutes or another scan. Changed files are skipped.",
  ],
  [
    "After cleanup",
    "Downloads and builds can be slower and offline installs can fail. Review the moved files before permanently removing them through your operating system. Bough never empties your Trash.",
  ],
);
topic(
  "logs",
  work,
  "Inspect service logs",
  "Open Groves and choose Logs next to a service. Bough reads the latest 300 lines and refreshes every five seconds while the dialog is visible.",
  [
    "Find a problem",
    "Search for a request ID or a message and narrow the list by severity. Levels are inferred from text, so switch to All levels to check surrounding context. Line numbers refer to the current snapshot.",
  ],
  [
    "Keep a snapshot",
    "Pause polling while investigating. Refresh requests a new snapshot. Copy and Download include only the filtered lines. Review them for private information before sharing.",
  ],
  [
    "Check service health",
    "A running process may still be initializing. Use the service's own health endpoint or client to verify readiness. Inspect runtime status if no output appears.",
    null,
    "help",
  ],
);
topic(
  "agents",
  work,
  "Codex, Claude and other agents",
  "Use a separate Git worktree for each parallel task. Start from a repository with a commit. Run these commands in separate terminals.",
  [
    "Backend with Codex",
    "Give this agent private PostgreSQL and Redis data. Open Agents to see its worktree, dependencies and live resource use.",
    "bough codex backend --postgres --redis",
  ],
  [
    "Frontend with Claude Code",
    "Use --manual to skip service detection. The frontend can call the backend through its local API.",
    "bough claude frontend --manual",
  ],
  [
    "Another tool or a shell",
    "Replace sh with a trusted CLI. New worktrees start from the committed revision. Install dependencies and prepare local settings in each checkout.",
    "bough agent review --manual -- sh",
  ],
  [
    "Resume and inspect",
    "Exit normally to stop managed services. Reuse a name to resume files and data. Ports can change. Chat history is managed by the agent. Independent processes launched outside Bough are untracked.",
    "bough list",
  ],
  [
    "Sharing a Grove",
    "Choose distinct Grove names and host ports when you need separate Linux data. Two agents pointing at the same Grove share writes. All sessions share your Mac account and permissions.",
  ],
);
topic(
  "linux",
  work,
  "Versions, Dockerfiles and Compose",
  "Use the Library for individual packages, a Grove for shared application services, or the Linux CLI for a custom build.",
  [
    "Select a package version",
    "Library → Versions offers Linux tags and a custom tag or digest. Check ARM64 compatibility on Apple silicon. Native installation uses the configured Homebrew formula. A named volume keeps data across stops.",
  ],
  [
    "Build an image",
    "Start the VM, then run the build from the folder with your Dockerfile. For this example the image must listen on port 8080. Pick a free host port.",
    "bough vm start\nbough build -t demo-api -f Dockerfile .\nbough run --rm -p 127.0.0.1:8088:8080 demo-api",
  ],
  [
    "Use existing Compose files",
    "In a trusted Git repository, open an agent shell. Make sure the Compose file is committed. The wrapper passes a project name to the shared Linux runtime. Review fixed ports, mounts and external volumes before starting.",
    "bough agent compose-test --manual -- sh",
  ],
  [
    "Inside the worktree",
    "Run these commands in order. Stop the stack after testing. Runtime support varies by Compose feature. Exiting the shell alone leaves the stack running.",
    "bough compose up -d\nbough compose ps\nbough compose stop",
  ],
  [
    "Inspect the VM",
    "These commands show the shared profile and Linux workloads. Stop the VM only when no other projects need it.",
    "bough vm status\nbough ctl ps",
  ],
);
topic(
  "resources",
  work,
  "Memory, CPU and sleep",
  "Open Resources and select a Grove or workload type. Charts default to five seconds while the tab is visible. Choose 15 or 30 seconds to reduce polling. Pause freezes the view.",
  [
    "Understand totals",
    "Mac footprint counts each identified host process once. It includes the dashboard server, native services, agent trees and verified VM. Linux workloads are inside the VM. Their chart is a separate breakdown. Mac usage is estimated from anonymous, wired and compressed memory and includes other applications. Browser tabs are not individually attributed.",
    "bough stats",
  ],
  [
    "Low power services",
    "In Library → Versions choose Low power. The CPU limit defaults to half a core. Grafana uses a 224 MiB limit in that preset. Large queries and plugins may need more. Supported Go images also get a soft heap target and reduced parallelism. A memory limit can terminate the service if it is too low. Check logs and raise the limit if necessary.",
    "image: grafana/grafana:latest\nmemory: 224\ncpus: 0.5\neco: true",
  ],
  [
    "Protect scheduled work",
    "Linux images, Grafana and Prometheus stay awake. Automatic stop timers are disabled. Native databases start on first use and default to Keep awake. Use --keep-awake to override an idle option.",
    "bough agent api --redis --keep-awake -- sh",
  ],
  [
    "Sleep a private database",
    "Use --idle only for a private PostgreSQL or Redis session without scheduled tasks. Bough checks open connections, background work and persistence before a graceful stop. Unknown state keeps the service awake. Reconnect to start it again.",
    "bough exec --name compact --redis --idle 300 -- sh",
  ],
  [
    "Keep the VM off",
    "Use bough plan to inspect native matches and manual services. BOUGH_VM=off blocks Linux VM startup through Bough. A Linux Grove may start a previously configured VM on demand. The shared VM never stops automatically.",
    "BOUGH_VM=off bough exec --redis -- sh",
  ],
);
topic(
  "help",
  work,
  "Troubleshooting",
  "Start with the smallest check that isolates the failure. Logs can contain private values. Review them before sharing.",
  [
    "Port already in use",
    "Find the listener on the chosen host port. Pick another free host port for a new service or stop the specific Grove that owns it.",
    "lsof -nP -iTCP:5544 -sTCP:LISTEN",
  ],
  [
    "Missing service or connection refused",
    "Verify the selected Grove, inspect Logs and wait for readiness. Check that the Mac app uses the published host port. Review the project's environment loader and any hardcoded credentials.",
    "bough plan\nbough vm status\nbough ctl ps -a",
  ],
  [
    "Version or storage conflict",
    "Check grove.yaml against the existing Grove. Use a fresh name and new ports to test changed versions. Back up and validate data before replacing any database. Avoid opening a PostgreSQL data directory with an incompatible major version.",
    "bough check",
  ],
  [
    "Dashboard offline",
    "Reopen the local dashboard. Reload an existing tab after a restart to refresh its session. If the CLI is missing from PATH on this Mac, use ~/.local/bin/bough.",
    "bough ui",
  ],
);
function recipe(id, title, intro, command, wiring, test, mode = "--postgres") {
  const db = mode.includes("--postgres");
  topic(
    id,
    stacks,
    title,
    intro,
    [
      "Launch from the project root",
      "Use this example with your existing project scripts and toolchain. Adjust the entry point and flags to match your project.",
      "bough exec --name " + id + " " + mode + " -- " + command,
    ],
    ["Connect the application", wiring],
    [
      "Run a separate test session",
      "Use a distinct session name for tests. " +
        (db
          ? "Initialize your test schema first. Check the target database before running migrations."
          : "Replace the test command with your project's test script."),
      "bough exec --name " + id + "-test " + mode + " -- " + test,
    ],
    [
      "Adapt this recipe",
      db
        ? "Remove unused services. Use a Grove for fixed versions, shared data or drivers that need separate connection fields."
        : "Run your backend in another terminal. Provide its development API address to the client.",
      null,
      db ? "grove" : "any",
    ],
  );
}
recipe(
  "node",
  "Node.js · Express · NestJS · Fastify",
  "For server-side JavaScript or TypeScript with an npm dev script. Works with other package managers by changing the command.",
  "npm run dev",
  "Read process.env.PORT and process.env.HOST when binding the server. Pass process.env.DATABASE_URL to your PostgreSQL client or Prisma configuration and process.env.REDIS_URL to your Redis client. Check your dotenv precedence.",
  "npm test",
  "--postgres --redis",
);
recipe(
  "next",
  "Next.js · Nuxt · Remix · SvelteKit",
  "For full-stack web projects. Use a server-only database connection and an installed dev script.",
  "npm run dev",
  "Read DATABASE_URL in the server runtime. Keep it out of client bundles and public environment variables. If your dev server ignores PORT, use the port flag supported by your script. For a frontend-only project choose --manual.",
  "npm test",
);
recipe(
  "web",
  "React · Vue · Angular · Vite · Astro",
  "For browser projects that talk to a separate API. This example uses a Vite dev script.",
  'sh -c \'npm run dev -- --host "$HOST" --port "$PORT"\'',
  "Use your project's public API base URL or local development proxy. For an Angular CLI project with a start script, substitute npm start for npm run dev and use its host and port options. Browser code should call the API directly.",
  "npm test",
  "--manual",
);
recipe(
  "django",
  "Django",
  "Activate your Python virtual environment and install your project requirements first.",
  "sh -c 'python manage.py runserver \"$HOST:$PORT\"'",
  "Map DATABASE_URL to DATABASES in local settings using your project's PostgreSQL URL parser. Django settings must explicitly consume the URL. To migrate the same private database, stop the server and reuse --name django with python manage.py migrate.",
  "python manage.py test",
);
recipe(
  "python",
  "FastAPI · Flask · Starlette · Litestar",
  "For ASGI projects with Uvicorn, or Flask with its own development server.",
  'sh -c \'python -m uvicorn main:app --reload --host "$HOST" --port "$PORT"\'',
  'Replace main:app with your import path. For Flask use python -m flask --app app run --host "$HOST" --port "$PORT" in the same shell wrapper. Read os.environ["DATABASE_URL"] and select the driver expected by your ORM.',
  "python -m pytest",
);
recipe(
  "rails",
  "Ruby on Rails · Sinatra",
  "Use the Ruby and bundle selected for your project.",
  'sh -c \'bundle exec rails server -b "$HOST" -p "$PORT"\'',
  "Check config/database.yml and DATABASE_URL together. Configure your cache or jobs with REDIS_URL. For Sinatra replace the Rails command with your Rack entry point. Use the same session name for schema preparation.",
  "bundle exec rails test",
  "--postgres --redis",
);
recipe(
  "php",
  "Laravel · Symfony · PHP",
  "For Composer projects using PostgreSQL. This example launches Laravel.",
  'sh -c \'php artisan serve --host="$HOST" --port="$PORT"\'',
  "Use the PostgreSQL connection in config/database.php and map its URL to DATABASE_URL. If your project expects DB_URL, export DB_URL=$DATABASE_URL inside the shell. For Symfony run your development server with Doctrine configured to read DATABASE_URL.",
  "php artisan test",
);
recipe(
  "java",
  "Spring Boot · Java · Kotlin · Quarkus",
  "For JVM services built with Maven or Gradle. This example uses the Maven wrapper.",
  "./mvnw spring-boot:run",
  "Bind server.port to the session PORT in Spring configuration. Convert the PostgreSQL URL into a JDBC URL plus separate username and password in your app, or use the Grove example with fixed fields. For Gradle use ./gradlew bootRun. For Quarkus use ./mvnw quarkus:dev.",
  "./mvnw test",
);
recipe(
  "dotnet",
  "ASP.NET Core · .NET",
  "From the directory containing your application project, use the local .NET SDK.",
  "sh -c 'dotnet run --no-launch-profile --urls \"http://$HOST:$PORT\"'",
  "Read DATABASE_URL with Environment.GetEnvironmentVariable and map the URI components to your provider's connection-string builder. For fixed connection strings, run the app normally against a Grove.",
  "dotnet test",
);
recipe(
  "go",
  "Go · Gin · Echo · Fiber",
  "For a Go module whose main package is in the project root.",
  "go run .",
  'Read os.Getenv("DATABASE_URL") with a compatible PostgreSQL driver. Construct the listen address from HOST and PORT. Replace the dot with ./cmd/api when that is your entry point.',
  "go test ./...",
);
recipe(
  "rust",
  "Rust · Axum · Actix Web · Rocket",
  "For an existing Cargo application with a PostgreSQL driver.",
  "cargo run",
  'Read std::env::var("DATABASE_URL") in your database configuration. Parse PORT as a u16 and bind to HOST. If you use compile-time SQL checks, prepare the schema in the same named session first.',
  "cargo test",
);
recipe(
  "elixir",
  "Elixir · Phoenix",
  "For a Mix project with Phoenix and Ecto.",
  "mix phx.server",
  'Configure your development Repo with System.fetch_env!("DATABASE_URL"). Read PORT and convert it to an integer for the endpoint. Check test environment overrides before running Mix tests.',
  "mix test",
);
recipe(
  "mobile",
  "Flutter · React Native · Expo · iOS · Android",
  "For mobile clients backed by a separate local API. This example starts Flutter.",
  "flutter run",
  "Use npx expo start for Expo, or run a native client through Xcode or Android Studio. Configure the API URL reachable from the simulator or device. A physical device has its own localhost. Keep database credentials on the API server.",
  "flutter test",
  "--manual",
);
recipe(
  "desktop",
  "Electron · Tauri · desktop apps",
  "Launch an existing desktop project's dev script. This example uses Electron with npm.",
  "npm run dev",
  "For a Rust Tauri setup use cargo tauri dev if installed. Put any local database connection in the trusted backend process. Add --postgres instead of --manual when the backend needs its own private database.",
  "npm test",
  "--manual",
);
recipe(
  "data",
  "Jupyter · Python workers · data tools",
  "Activate your environment before launching a notebook or a queue worker.",
  "jupyter lab",
  "Read DATABASE_URL and REDIS_URL in the kernel environment. For a worker, replace jupyter lab with its foreground command. Use a shared Grove when the API and worker need to see the same jobs. Avoid displaying connection strings in notebook output.",
  "python -m pytest",
  "--postgres --redis",
);

const find = (id) => topics.find((t) => t.id === id);
function article(t) {
  return (
    `<small class="guideCategory">${esc(t.group)}</small><h2>${esc(t.title)}</h2><p>${esc(t.intro)}</p>` +
    t.steps
      .map(
        ([title, text, code, related]) =>
          `<h3>${esc(title)}</h3><p>${esc(text)}</p>` +
          (code
            ? `<div class="snippet"><pre><code>${esc(code)}</code></pre><button type="button" aria-label="Copy code for ${esc(title)}">Copy</button></div>`
            : "") +
          (related
            ? `<a href="#docs/${related}">${esc(find(related).title)} →</a>`
            : ""),
      )
      .join("")
  );
}
export function mount(root) {
  const id = location.hash.split("/")[1];
  const current = find(id) || topics[0];
  document.title = current.title + " · Bough Docs";
  if (!root.querySelector(".guide")) {
    root.innerHTML = `<div class="guide"><div class="guideIndex">
      <label class="search">${icon("search", 18)}<input type="search" id="guideQuery" aria-label="Search documentation" placeholder="Search guides…"><kbd>/</kbd></label>
      <div class="guideLinks" role="navigation" aria-label="Documentation"></div>
      </div><article class="guidePage" tabindex="-1"></article></div>`;
    root.querySelector(".guidePage").onclick = async (e) => {
      const btn = e.target.closest(".snippet button");
      if (!btn) return;
      try {
        await navigator.clipboard.writeText(
          btn.parentNode.querySelector("code").textContent,
        );
        btn.textContent = "Copied";
        setTimeout(() => (btn.textContent = "Copy"), 1400);
      } catch {
        notify("Select the command to copy it manually.");
      }
    };
  }
  const query = root.querySelector("#guideQuery");
  const links = root.querySelector(".guideLinks");
  const page = root.querySelector(".guidePage");
  const select = (t) => {
    if (page.dataset.id === t?.id && t) return;
    page.dataset.id = t?.id || "";
    page.innerHTML = t
      ? article(t)
      : "<h2>No guides found</h2><p>Try a framework name, a tool or a command.</p>";
  };
  function list(searching) {
    const terms = query.value.trim().toLowerCase().split(/\s+/);
    const matches = topics.filter((t) => {
      const haystack = [t.title, t.group, t.intro, ...t.steps.flat()]
        .join(" ")
        .toLowerCase();
      return terms.every((term) => haystack.includes(term));
    });
    const active = searching
      ? matches.find((t) =>
          t.title.toLowerCase().includes(query.value.trim().toLowerCase()),
        ) || matches[0]
      : current;
    let last = "";
    links.innerHTML = matches
      .map((t) => {
        const heading = t.group !== last ? `<h3>${esc(t.group)}</h3>` : "";
        last = t.group;
        return (
          heading +
          `<a href="#docs/${t.id}" ${t === active ? 'aria-current="page"' : ""}>${esc(t.title)}</a>`
        );
      })
      .join("");
    select(active);
    const link = links.querySelector("[aria-current]");
    if (link && links.scrollWidth > links.clientWidth)
      links.scrollLeft = link.offsetLeft - links.offsetLeft;
    if (link && links.scrollHeight > links.clientHeight)
      links.scrollTop = Math.max(0, link.offsetTop - 140);
  }
  query.oninput = () => list(Boolean(query.value.trim()));
  query.onkeydown = (e) => {
    if (e.key === "Enter" && page.dataset.id)
      location.hash = "docs/" + page.dataset.id;
  };
  const changed = page.dataset.id !== current.id;
  if (query.value && page.dataset.route === location.hash) return;
  page.dataset.route = location.hash;
  if (changed) query.value = "";
  list(false);
  if (changed && id) {
    page.focus({ preventScroll: true });
    page.scrollIntoView({ block: "start" });
  }
}
