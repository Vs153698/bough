const $ = (s) => document.querySelector(s);
const esc = (s) =>
  String(s ?? "").replace(
    /[&<>"']/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ],
  );
const paths = {
  storage: "M6 4h12l4 10v6H2v-6z M2 14h20m-5 3h1",
  docs: "M12 6C9 4 6 4 2 5v14c4-1 7-1 10 1 3-2 6-2 10-1V5c-4-1-7-1-10 1Zm0 0v14",
  usage: "M3 13h4l3-9 4 16 3-9h4",
  library: "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
  services: "M3 4h18v6H3z M3 14h18v6H3z M7 7h1 M7 17h1",
  agents: "M8 9l3 3-3 3 M14 15h3 M3 4h18v16H3z",
  runtime:
    "M5 5h14v14H5z M9 9h6v6H9z M9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3",
  plus: "M12 5v14 M5 12h14",
  close: "M6 6l12 12 M18 6 6 18",
  refresh: "M20 10a8 8 0 1 0-1 7 M20 4v6h-6",
  search: "M16 16l5 5 M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0",
  download: "M12 3v12m-5-5 5 5 5-5 M4 15v5h16v-5",
  play: "M6 4v16l14-8Z",
  stop: "M6 6h12v12H6z",
  check: "M4 12l5 5L20 6",
  box: "m12 2 9 5v10l-9 5-9-5V7Z M3 7l9 5 9-5 M12 12v10",
  monitor: "M3 4h18v13H3z M8 21h8m-4-4v4",
  drive: "M6 4h12l4 10v6H2v-6z M2 14h20m-5 3h1",
};
const icon = (key, size = 16) =>
  `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[key]}"/></svg>`;
const catalog = [
  [
    "grafana",
    "Grafana",
    "#ed760e",
    "Monitoring",
    "Build dashboards for metrics, logs, and traces.",
  ],
  [
    "prometheus",
    "Prometheus",
    "#e64c2b",
    "Monitoring",
    "Collect and query time-series metrics.",
  ],
  [
    "redis",
    "Redis",
    "#d8372c",
    "Cache",
    "In-memory cache with persistent local storage.",
  ],
  [
    "postgresql",
    "PostgreSQL",
    "#326b96",
    "Database",
    "Relational database with full SQL support.",
  ],
  [
    "nginx",
    "NGINX",
    "#009539",
    "Web server",
    "Serve static sites or reverse proxy local apps.",
    "nginx:alpine",
    80,
    8080,
    64,
  ],
  [
    "mongodb",
    "MongoDB",
    "#299753",
    "Database",
    "Store and query JSON-like documents.",
    "mongo:8",
    27017,
    27017,
    512,
    "/data/db",
  ],
  [
    "rabbitmq",
    "RabbitMQ",
    "#e85a08",
    "Messaging",
    "Route messages through AMQP queues.",
    "rabbitmq:4-alpine",
    5672,
    5672,
    384,
    "/var/lib/rabbitmq",
  ],
  [
    "clickhouse",
    "ClickHouse",
    "#998000",
    "Analytics",
    "Analyze events in a column-oriented database.",
    "clickhouse/clickhouse-server:latest",
    8123,
    8123,
    768,
    "/var/lib/clickhouse",
  ],
  [
    "docker",
    "Mailpit",
    "#2678ce",
    "Email",
    "Capture development email and inspect it in a browser.",
    "axllent/mailpit:latest",
    8025,
    8025,
    128,
  ],
].map(
  ([
    id,
    name,
    color,
    category,
    description,
    image,
    internal,
    host,
    memory,
    volume,
  ]) => ({
    id,
    name,
    color,
    category,
    description,
    image,
    internal,
    host,
    memory,
    volume,
  }),
);
const routePage = () => location.hash.slice(1).split("/")[0] || "services";
const pages = {
  library: [
    "Service library",
    "Choose a native tool or a versioned service for your Grove.",
    "Add Grove",
  ],
  services: [
    "Groves",
    "Each Grove has its own network, data, and service controls.",
    "Add Grove",
  ],
  usage: [
    "Resources",
    "Live CPU and memory for Bough services and agent sessions.",
    "Refresh",
  ],
  agents: [
    "Agents",
    "Track coding sessions, their worktrees, and private services.",
    "New agent",
  ],
  runtime: ["Runtime", "Choose how Linux images run on this Mac.", "Refresh"],
  storage: [
    "Storage",
    "Review old caches and see what uses local disk space.",
    "Scan disk",
  ],
  docs: [
    "Docs",
    "Set up a project, connect a framework, or troubleshoot a local service.",
    "Add Grove",
  ],
};
let state,
  logos = {},
  page = routePage(),
  filter = "All",
  pending = false,
  noticeTimer,
  action;
const active = (i) => ["Listening", "Running", "Sleeping"].includes(i.state);
function mark(c) {
  return `<span class="mark" style="color:${c.color}"><svg width="29" height="29" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="${logos[c.id] || logos.docker}"/></svg></span>`;
}
const button = (id, label, ico = "", style = "") =>
  `<button type="button" data-act="${esc(id)}" class="${style}">${ico ? icon(ico, 15) : ""}${esc(label)}</button>`;
const badge = (s, live) =>
  `<span class="badge ${live ? "live" : ""}">${live ? "<i></i>" : icon(s === "Native" ? "monitor" : "box", 15)}${esc(s)}</span>`;
function nativeFor(c) {
  return state.native.find((n) => n.id === c.id);
}
const card = (c) => {
  const n = nativeFor(c) || { installed: false },
    a = n && active(n);
  let control = c.image
    ? button("add:" + c.id, "Versions", "plus")
    : !n.installed && !state.brew
      ? ""
      : !n.installed
        ? button("install:" + c.id, "Install", "download")
        : a
          ? button("services", "Manage")
          : button("start:" + c.id, "Start", "play", "ready");
  return `<article class="card"><div class="item">${mark(c)}<div><h3>${c.name}</h3><div class="meta">${c.category}</div></div></div><p>${c.description}</p><div class="actions">${badge(a ? n.state : c.image ? "Image" : n.installed ? "Installed" : "Native", a)}<div class="item">${!c.image ? button("add:" + c.id, "Versions") : ""}${control}</div></div></article>`;
};
function nestNames() {
  return [
    ...new Set(
      state.images
        .filter((s) => s.engine === "colima")
        .map((s) => s.nest || "default"),
    ),
  ].sort();
}
function services() {
  if (state.offline)
    return empty(
      "Set up WSL for Groves",
      "Storage and Docs are available. Install Bough inside WSL to manage workloads.",
      "runtime",
      "Open Runtime",
    );
  const groups = nestNames().map((n) => [
    n,
    state.images.filter(
      (s) => s.engine === "colima" && (s.nest || "default") === n,
    ),
  ]);
  groups.push(["Native tools", state.native.filter((n) => n.installed)]);
  return (
    groups
      .filter(([, items]) => items.length)
      .map(([name, items], index) => {
        const native = name === "Native tools",
          live = items.filter(active).length;
        const checking = !native && !liveState;
        const tools = checking
          ? statusSkeleton
          : native
            ? ""
            : button("view:" + name, "Resources", "usage") +
              button("extend:" + name, "Add service", "plus") +
              button(
                (live ? "sleep:" : "wake:") + name,
                live ? "Stop Grove" : "Start Grove",
                live ? "stop" : "play",
              );
        return `<article class="panel nest"><div class="row"><div><h2>${esc(name)}</h2><small>${checking ? "Checking status…" : live + " of " + items.length + " active"} · ${native ? "On this computer" : "Private network"}</small></div><div class="item">${tools}</div></div>${items.map(serviceRow).join("")}</article>`;
      })
      .join("") ||
    empty(
      "Create your first Grove",
      "Choose a package or open a grove.yaml file.",
      "new-grove",
      "Add Grove",
    )
  );
}
const statusSkeleton =
  '<span class="skeleton checking" aria-hidden="true"><i></i></span>';
function serviceRow(s) {
  const native = !s.engine;
  const c = catalog.find((c) =>
    native ? c.id === s.id : c.image === s.image,
  ) ||
    catalog.find((c) =>
      s.image?.startsWith(c.id === "postgresql" ? "postgres:" : c.id + ":"),
    ) || {
      id: s.image?.includes("minio") ? "minio" : "docker",
      color: "#2678ce",
    };
  const port =
    s.image?.includes("minio") && s.ports?.includes(9001)
      ? 9001
      : s.host || s.port;
  const policy = active(s)
    ? native && s.idleSeconds
      ? " · Idle sleep 5m"
      : " · Keep awake"
    : "";
  const wakeControl =
    !native && s.state === "Sleeping"
      ? button("wake-service:" + s.id, "Wake", "play")
      : "";
  const web =
    active(s) &&
    port &&
    s.state !== "Listening" &&
    !["postgresql", "redis", "mongodb", "rabbitmq"].includes(c.id);
  const ports = (s.ports || [port])
    .filter(Boolean)
    .map((p) => ":" + Number(p))
    .join(" · ");
  const budget = s.memory
    ? " · " +
      Number(s.memory) +
      " MiB limit" +
      (s.cpus ? " · " + Number(s.cpus) + " CPU" : "")
    : "";
  const links = web
    ? `<a class="button" target="_blank" rel="noreferrer" href="http://127.0.0.1:${Number(port)}/">Open ↗</a>`
    : "";
  return `<div class="row nestService"><div class="item">${mark(c)}<div><h3>${esc(native ? c.name : s.name)}</h3><small>${esc(native ? s.formula : s.image)} · ${ports || "Internal"}${budget}${policy}</small></div></div><div class="item">${!native && !liveState ? statusSkeleton : badge(s.state, active(s)) + `${wakeControl}${links}${s.url ? button("connect:" + s.id, "Connection") : ""}${button("logs:" + s.id, "Logs")}${button((active(s) ? "stop:" : "start:") + s.id, active(s) ? "Stop" : "Start", active(s) ? "stop" : "play", active(s) ? "" : "ready")}${!native && !active(s) && !s.protected ? button("remove:" + s.id, "Remove") : ""}`}</div></div>`;
}
function empty(title, msg, cmd, label) {
  return `<div class="empty"><h2>${title}</h2><p>${msg}</p>${button(cmd, label)}</div>`;
}
function agents() {
  const cards = state.agents
    .map(
      (a, i) =>
        `<article class="panel"><div class="row"><h3>${esc(a.tool || "Worktree")} · ${esc(a.name)}</h3>${badge(a.running ? "Running" : "Stopped", a.running)}</div><p>${esc(a.path)}</p><small>${esc(a.services?.join(" · ") || "No private services")}${a.running ? " · Port " + Number(a.port) : ""}</small><p data-pid="${Number(a.pid)}">${a.running ? '<span class="skeleton" aria-label="Measuring"><i></i></span>' : ""}</p><div class="item">${button("path:" + i, "Copy path")}${!a.running && a.project ? button("resume:" + i, "Resume", "play") : ""}</div></article>`,
    )
    .join("");
  return (
    cards +
    `<article class="panel"><h3>Launch from a project folder</h3><p>Run these in separate terminals. Each session appears here automatically and gets its own branch and service data.</p><pre>bough codex backend<br>bough claude frontend</pre>${button("agent", "New agent", "plus")}</article>`
  );
}
function runtime() {
  if (state.os !== "macos") {
    return `<article class="panel"><h3>${state.os === "windows" ? "Windows and WSL" : "Linux runtime"}</h3>
    <p>Storage scans your computer directly. Linux services use nerdctl and containerd in the bough namespace. ${state.os === "windows" ? "Install the Linux bough binary on PATH inside WSL and use Linux project paths. Restart this dashboard after changing WSL settings." : "Install native tools with your package manager."}</p>
    ${button("vm:status", "Runtime status")} ${button("quit", "Quit dashboard")}</article>`;
  }
  return `<article class="panel"><div class="row"><h3>Linux runtime</h3>${badge(state.colima ? "Installed" : "Not installed", state.colima)}</div><p>Linux images need a Linux kernel. Colima runs one small virtual machine (VM) shared by all your Groves on this Mac. Native services run directly on macOS.</p><p>Use native services to keep the VM off. Linux Groves can start an existing VM on demand. Choose a memory limit only when starting a stopped VM. Lower limits may cause failed builds.</p><p>Services stay awake for background work. Stop the VM explicitly when every project is finished.</p><div class="item">${state.colima ? button("vm:start", "Start VM", "play") + button("vm:status", "Check status") + button("vm:stop", "Stop VM", "stop") : button("install-vm", "Install Colima", "download")}</div></article>
 <article class="panel"><h3>Native services</h3><p>Homebrew tools run directly on this Mac. PostgreSQL and Redis start on first connection. Keep awake is the default. Only opt into sleep for private databases with no scheduled jobs. Grafana and Prometheus stay awake.</p><p>Native services stop when the dashboard server exits. Linux services persist independently.</p>${button("quit", "Quit dashboard")}</article>`;
}
function skeleton(view) {
  const block = (type, lines = 3) =>
    `<div class="panel skeleton ${type}" aria-hidden="true">${"<i></i>".repeat(lines)}</div>`;
  if (view === "library") return block("tile", 5).repeat(6);
  if (view === "usage")
    return (
      `<div class="trends">${block("trend").repeat(2)}</div>` + block("rows", 5)
    );
  return view === "services" ? block("rows", 5) : block("", 4).repeat(2);
}

let liveState = false;
function render() {
  if (!Object.hasOwn(pages, page)) page = "library";
  const [title, lead, call] = pages[page],
    count = state ? nestNames().length : "";
  $("nav").innerHTML = Object.entries(pages)
    .map(
      ([key, [label]]) =>
        `<button data-act="${key}" ${key === page ? 'aria-current="page"' : ""}>${icon(key, 18)}${key === "library" ? "Library" : label}${key === "services" ? `<em>${count}</em>` : ""}</button>`,
    )
    .join("");
  document.title = title + " · Bough";
  $("h1").textContent = $("#crumb").textContent = title;
  $("#lead").textContent = lead;
  $("#primary").innerHTML =
    icon(["runtime", "usage"].includes(page) ? "refresh" : "plus", 17) + call;
  $("#tools").hidden = page !== "library";
  const loading = !state || (page === "services" && !liveState);
  $("#primary").disabled = loading;
  $("#content").className = page === "library" ? "grid" : "";
  $("#content").setAttribute("aria-busy", String(loading));
  if (state) {
    $(".machine b").textContent =
      state.os === "macos"
        ? "This Mac"
        : state.os === "windows"
          ? "Windows"
          : "Linux";
    const disk = state.disk,
      free = disk.free / 1048576;
    $("#storage").innerHTML =
      `<div class="${free < 8 ? "low" : ""}"><div class="row"><span>${icon("drive")} &nbsp;Local disk</span>${(100 - (disk.free * 100) / disk.total).toFixed(0)}%</div><div class="gauge"><div style="width:${100 - (disk.free * 100) / disk.total}%"></div></div><small>${free.toFixed(1)} GiB free of ${Math.round(disk.total / 1048576)} GiB</small></div>` +
      button("storage", "Manage storage", "drive");
    $("#arch").textContent =
      state.os === "macos" && state.arch === "aarch64"
        ? "Apple silicon · arm64"
        : state.arch;
  }
  if (page === "docs") {
    const root = $("#content");
    root.setAttribute("aria-busy", "false");
    if (!root.querySelector(".guide")) root.innerHTML = skeleton("docs");
    import("/docs.js")
      .then(({ mount }) => {
        if (page === "docs") mount(root);
      })
      .catch(() => {
        if (page === "docs")
          root.textContent = "Could not load the guides. Reload this page.";
      });
    return;
  }
  if (!state) {
    $("#content").innerHTML = skeleton(page);
    return;
  }
  if (page === "storage") {
    $("#content").innerHTML = storagePanel();
    wireStorage();
    return;
  }
  if (page !== "library") {
    $("#content").innerHTML = { services, agents, runtime, usage }[page]();
    if (page === "agents") sample();
    if (page === "usage") {
      drawUsage();
      sample();
    }
    return;
  }
  $("#filters").innerHTML = ["All", "Native", "Images"]
    .map(
      (f) =>
        `<button data-act="filter:${f}" aria-pressed="${f === filter}">${f}</button>`,
    )
    .join("");
  const term = $("#search").value.toLowerCase().trim();
  const results = catalog.filter(
    (c) =>
      (filter === "All" || Boolean(c.image) === (filter === "Images")) &&
      [c.name, c.category, c.image, c.description]
        .join(" ")
        .toLowerCase()
        .includes(term),
  );
  $("#content").innerHTML =
    results.map(card).join("") ||
    empty(
      "No matching services",
      "Try another search or enter an image from a registry.",
      "new-grove",
      "Add Grove",
    );
}
async function api(data) {
  const res = await fetch("/api", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "X-Devnap": $("meta[name=devnap]").content,
    },
    body: JSON.stringify(data),
  });
  if (res.status === 403) throw Error("Dashboard restarted. Reload this page.");
  const result = await res.json();
  if (!res.ok) throw Error(result.error || "Request failed");
  return result;
}
function notify(message) {
  clearTimeout(noticeTimer);
  $("#notice").hidden = false;
  $("#notice").textContent = message;
  noticeTimer = setTimeout(() => ($("#notice").hidden = true), 4800);
}
let requestId = 0;
async function refresh() {
  const id = ++requestId;
  const live = page === "services";
  try {
    let next;
    if (live && !state) {
      const [snapshot, status] = await Promise.all([
        api({ op: "state", live: false }).then((local) => {
          if (id === requestId) {
            state = local;
            render();
          }
          return local;
        }),
        api({ op: "image_status" }).catch((error) => ({ error })),
      ]);
      if (snapshot.offline) {
        liveState = true;
        render();
        return;
      }
      if (status.error) throw status.error;
      next = { ...snapshot, images: status };
    } else {
      next = await api({ op: "state", live });
    }
    if (id !== requestId) return;
    if (!live && page === "services") return refresh();
    const unchanged =
      live === liveState && JSON.stringify(state) === JSON.stringify(next);
    state = next;
    liveState = live;
    if (!unchanged || page === "usage") render();
    $("#online").innerHTML = "<i></i> Local session";
  } catch (e) {
    if (id !== requestId) return;
    $("#online").textContent = "Offline";
    notify(e.message);
    if ($("#content").getAttribute("aria-busy") === "true") {
      $("#content").setAttribute("aria-busy", "false");
      $("#content").textContent =
        "Unable to reach Bough. Check the dashboard and refresh.";
    }
  }
}
function go(next) {
  page = next;
  if (location.hash !== "#" + page) location.hash = page;
  render();
  if (!state || (page === "services" && !liveState)) refresh();
}
window.onhashchange = () => {
  const next = routePage();
  if (next === "docs") {
    page = next;
    render();
  } else if (next !== page) go(next);
};
const dialog = $("dialog");
const field = (label, name, value = "", extra = "") =>
  `<label>${label}<input name="${name}" value="${esc(value)}" ${extra}></label>`;
const port = (label, name, value) =>
  field(label, name, value, 'type="number" min="1" max="65535"');
const warning = () =>
  state.disk.free < 8 * 1048576
    ? `<p class="warning">Only ${(state.disk.free / 1048576).toFixed(1)} GiB free. Downloads, image layers and data need additional space.</p>`
    : "";
function modal(title, body, ok, handler) {
  action = handler;
  $("#dialogTitle").textContent = title;
  $("#fields").innerHTML = body;
  $("#err").textContent = "";
  $("#submit").textContent = ok || "";
  $("#submit").hidden = !ok;
  $("#cancel").textContent = ok ? "Cancel" : "Close";
  if (!dialog.open) dialog.showModal();
}
async function perform(data, next = "services") {
  let result;
  try {
    result = await api(data);
  } catch (e) {
    if (data.op === "create" && e.message.includes("Created, but failed")) {
      await refresh();
      go("services");
      modal("Image added", "<p>" + esc(e.message) + "</p>");
      throw Error("Close this message to retry from Groves.");
    }
    throw e;
  }
  if (page !== next) {
    page = next;
    location.hash = next;
    render();
  }
  await refresh();
  return result;
}
const packages = {
  grafana: [
    "grafana/grafana",
    ["latest", "11.5.2", "10.4.3"],
    3000,
    256,
    "/var/lib/grafana",
  ],
  prometheus: [
    "prom/prometheus",
    ["latest", "v3.2.1", "v2.55.1"],
    9090,
    256,
    "/prometheus",
  ],
  postgresql: [
    "postgres",
    ["17-alpine", "16-alpine", "15-alpine", "14-alpine"],
    5432,
    384,
    "/var/lib/postgresql/data",
  ],
  redis: [
    "redis",
    ["7-alpine", "7.2-alpine", "6.2-alpine"],
    6379,
    128,
    "/data",
  ],
  nginx: ["nginx", ["alpine", "stable-alpine", "1.27-alpine"]],
  mongodb: ["mongo", ["8", "7", "6"]],
  rabbitmq: ["rabbitmq", ["4-alpine", "3.13-alpine", "4-management"]],
  clickhouse: ["clickhouse/clickhouse-server", ["latest", "24.8", "24.3"]],
  docker: ["axllent/mailpit", ["latest", "v1.21.8", "v1.20.0"]],
};
function groveForm() {
  modal(
    "Add Grove",
    `
    <p>Give this project its own network and persistent service data.</p>
    ${field("Grove name", "grove", "", 'required maxlength="50" placeholder="my-project"')}
    <label>First service<select name="service">
    ${catalog.map((c) => `<option value="${c.id}">${c.name}</option>`).join("")}
    <option value="">Custom image</option></select></label>
    <div class="importBox"><strong>Already have a project?</strong>
    <p>Set up multiple services together from a local file.</p>
    ${button("import", "Load grove.yaml", "download")}</div>`,
    "Continue",
    (f) => {
      const name = f.grove.trim();
      if (!/^[a-zA-Z0-9][a-zA-Z0-9_-]{0,49}$/.test(name))
        throw Error(
          "Enter a project name using letters, numbers, dashes or underscores.",
        );
      if (nestNames().includes(name))
        throw Error("This Grove exists. Use Add service on its card.");
      return () =>
        imageForm(
          catalog.find((c) => c.id === f.service),
          name,
        );
    },
  );
}
function importForm() {
  modal(
    "Load grove.yaml",
    `
    <p>Enter a trusted project file on this computer. Bough reads local variables from the adjacent .env file.</p>
    ${field("Absolute file path", "path", state.cwd + "/grove.yaml", "required")}
    <p>Run <code>bough init</code> from any project to create a starter file.</p>`,
    "Preview",
    async ({ path }) => {
      const { message } = await api({ op: "grove_check", path });
      return () =>
        modal(
          "Set up Grove",
          `<pre>${esc(message)}</pre>
        <p>Missing services will be created and stopped services started. Existing settings and data stay in place. On macOS the Linux VM starts if needed.</p>`,
          "Set up Grove",
          () => perform({ op: "grove_up", path }),
        );
    },
  );
}
function imageForm(c = {}, nest = "") {
  const [repo, tags, portNumber, memory, volume] = packages[c.id] || ["", []];
  const version = tags.length
    ? `<label>Version<select id="version">${tags.map((t) => `<option>${t}</option>`).join("")}<option value="">Custom tag or digest</option></select></label>`
    : "";
  const pg = c.id === "postgresql";

  const initial = tags.length ? repo + ":" + tags[0] : "";
  modal(
    c.name ? "Add " + c.name : "Add service",
    `
 <div class="row">${field("Grove", "nest", nest, 'list="nestNames" required placeholder="my-project"')}<datalist id="nestNames">${nestNames()
   .map((v) => '<option value="' + esc(v) + '"></option>')
   .join("")}</datalist>
 ${field("Service name", "name", c.name?.toLowerCase(), 'required maxlength="50" placeholder="my-app"')}</div>
 ${version}
 ${field("Image reference", "image", initial, 'required placeholder="registry.example.com/team/app:tag"')}
 <input type="hidden" name="engine" value="colima">
 <div class="row">${port("Host port", "host", c.host || portNumber)}${port("Service port", "internal", c.internal || portNumber)}${field("RAM (MiB)", "memory", c.memory || memory || 256, 'type="number" min="32" max="8192" required')}</div>
 <div class="row"><label>Resource profile<select name="profile"><option value="balanced">Balanced</option><option value="eco">Low power</option></select></label>
 ${field("CPU cores", "cpus", 1, 'required type="number" min="0.1" max="2" step="0.1"')}</div>
 <p id="budgetHint">Leave both ports blank for no published port. Memory is a hard ceiling.</p>
 <label><input name="start" type="checkbox" checked> Start after adding</label>
 ${pg ? field("Local PostgreSQL password", "password", "", 'required type="password" autocomplete="new-password"') : ""}
 <details><summary>Data, environment and arguments</summary>
 ${field("Persistent data directory in service", "volume", c.volume || volume, 'placeholder="/data"')}
 <label>Environment · one KEY=value per line<textarea name="env" placeholder="APP_MODE=development"></textarea></label>
 <label>Command and arguments · one per line<textarea name="args"></textarea></label>
 <p>Use local development values only. Environment variables are visible to the service runtime. A named volume survives removal.</p></details>
 ${warning()}`,
    "Add service",
    async (f) => {
      if (!!f.host !== !!f.internal)
        throw Error("Enter both ports, or leave both empty.");
      if (!state.colima)
        throw Error("Open Runtime to configure Linux services.");
      if (pg) {
        f.env += "\nPOSTGRES_PASSWORD=" + f.password;
        delete f.password;
      }
      await perform({
        ...f,
        op: "create",
        eco: f.profile === "eco",
        cpus: +f.cpus,
        start: !!f.start,
        host: +f.host || null,
        internal: +f.internal || null,
        memory: +f.memory,
      });
    },
  );
  const form = $("#form").elements;
  form.profile.onchange = () => {
    const low = form.profile.value === "eco";
    form.cpus.value = low ? 0.5 : 1;
    if (c.id === "grafana") form.memory.value = low ? 224 : 256;
    $("#budgetHint").textContent = low
      ? "Half a core by default. Supported Go services use one worker and a soft memory target. Low limits can interrupt heavy workloads."
      : "Memory is a hard ceiling. Leave both ports blank for no published port.";
  };
  if (c.id === "grafana") {
    $("#budgetHint").textContent =
      "Try Low power for light dashboards. For larger queries or plugins, allow more memory.";
  }
  if (version) {
    const input = $("#form").elements.image,
      select = $("#version");
    select.onchange = () => {
      if (select.value) input.value = repo + ":" + select.value;
      else {
        input.focus();
        input.select();
      }
    };
    input.oninput = () => {
      select.value = tags.find((t) => input.value === repo + ":" + t) || "";
    };
  }
}
function agentForm() {
  modal(
    "New agent",
    `<p>Opens a new Terminal window. Reuse a name to resume an existing worktree.</p>
 ${field("Git project · absolute path", "repo", state.cwd, "required")}
 <div class="row">${field("Name", "name", "", 'required placeholder="backend"')}<label>Launch<select name="cli"><option value="codex">Codex</option><option value="claude">Claude Code</option><option value="shell">Shell</option></select></label></div>
 <label><input type="checkbox" name="auto" checked> Detect installed services from project files</label>
 <label><input type="checkbox" name="redis"> Private Redis</label><label><input type="checkbox" name="postgres"> Private PostgreSQL</label>
 <p>Worktrees share your Mac account. Only run trusted tools.</p>`,
    "Open Terminal",
    async (f) => {
      await api({
        ...f,
        op: "agent",
        auto: !!f.auto,
        redis: !!f.redis,
        postgres: !!f.postgres,
      });
      go("agents");
      setTimeout(refresh, 1400);
    },
  );
}
function dialogInfo(title, value) {
  modal(title, `<pre>${esc(value || "No output yet.")}</pre>`);
}
async function handle(key) {
  const [op, id] = key.split(":");
  if (Object.hasOwn(pages, op)) return go(op);
  const c = catalog.find((c) => c.id === id);
  const s =
    state.native.find((i) => i.id === id) ||
    state.images.find((i) => i.id === id);
  const name = s?.name || c?.name;
  switch (op) {
    case "new-grove":
      return groveForm();
    case "import":
      return importForm();
    case "extend":
      return modal(
        "Add service",
        `<label>Package<select name="service">
        ${catalog.map((c) => `<option value="${c.id}">${c.name}</option>`).join("")}
        <option value="">Custom image</option></select></label>`,
        "Continue",
        (f) => () =>
          imageForm(
            catalog.find((c) => c.id === f.service),
            id,
          ),
      );
    case "view":
      scope = "nest:" + id;
      return go("usage");
    case "resume": {
      const a = state.agents[id];
      agentForm();
      const f = $("#form").elements;
      f.repo.value = a.project;
      f.name.value = a.name;
      f.cli.value = ["codex", "claude"].includes(a.tool) ? a.tool : "shell";
      f.redis.checked = a.services?.includes("redis");
      f.postgres.checked = a.services?.includes("postgresql");
      return;
    }
    case "wake-service":
      return perform({ op: "wake", id });
    case "sleep":
    case "wake": {
      const verb = op === "sleep" ? "stop" : "start";
      return modal(
        verb === "stop" ? "Stop Grove?" : "Start Grove?",
        "<p>This will " +
          verb +
          " all services in " +
          esc(id) +
          ". Saved data stays on disk.</p>",
        verb === "stop" ? "Stop Grove" : "Start Grove",
        () => perform({ op: "nest", name: id, action: verb }),
      );
    }
    case "pause":
      usagePaused = !usagePaused;
      render();
      return;
    case "filter":
      filter = id;
      render();
      break;
    case "add":
      imageForm(c);
      break;
    case "agent":
      agentForm();
      break;
    case "path":
      await navigator.clipboard.writeText(state.agents[id].path);
      notify("Worktree path copied");
      break;
    case "install":
      modal(
        "Install " + name,
        `<p>Choose a native installation or a versioned service in a Grove.</p><label>Installation<select name="mode"><option value="native">Homebrew · ${esc(s.formula)}</option><option value="version">Select a Linux version…</option></select></label>${warning()}`,
        "Install",
        (f) =>
          f.mode === "version" ? () => imageForm(c) : perform({ op, id }),
      );
      break;
    case "start":
      if (s.engine)
        return modal(
          "Start " + name + "?",
          "<p>Resume this service with its existing resource limits and port settings.</p>",
          "Start",
          () => perform({ op, id }),
        );
      modal(
        "Start " + name,
        `<p>Listen on 127.0.0.1. ${id === "prometheus" ? "Keep 24 hours of metrics with a 256 MB block retention target." : id === "grafana" ? "Find the initial admin password under Connection." : "The server starts on the first connection."}</p>${port("Local port", "port", s.port)}${["redis", "postgresql"].includes(id) ? '<label>Idle policy<select name="policy"><option value="awake">Keep awake</option><option value="idle">Sleep after five idle minutes</option></select></label><p>Only enable sleep if this database has no scheduled or background jobs. Open connections keep it awake.</p>' : "<p>Monitoring stays awake for alerts and scraping.</p>"}`,
        "Start",
        (f) =>
          perform({ op, id, port: +f.port, idleOptIn: f.policy === "idle" }),
      );
      break;
    case "connect": {
      let value = s.url;
      if (id === "grafana")
        value +=
          "\nUser: admin\nInitial password: " +
          (await api({ op: "credential", id })).message;
      modal(
        name + " connection",
        `<p>Keep local credentials private.</p><pre>${esc(value)}</pre>`,
        "Copy URL",
        async () => {
          await navigator.clipboard.writeText(s.url);
          notify("URL copied");
        },
      );
      break;
    }
    case "logs":
      openLogs(id, name);
      break;
    case "stop":
    case "remove": {
      const remove = op === "remove";
      modal(
        (remove ? "Remove " : "Stop ") + name + "?",
        `<p>${remove ? "This removes the stopped service and its writable layer. Images and named volumes remain." : "Active connections will close. You can start the service again later."}</p>`,
        remove ? "Remove" : "Stop",
        () => perform({ op, id }),
      );
      break;
    }
    case "quit":
      modal(
        "Quit dashboard?",
        "<p>This stops dashboard-managed native services. Agent sessions and services stay active.</p>",
        "Quit",
        async () => {
          await api({ op: "quit" });
          page = "quit";
          setTimeout(() => {
            document.body.innerHTML =
              "<main><section><h1>Bough stopped</h1><p>Run bough ui in Terminal to reopen the dashboard.</p></section></main>";
          }, 100);
        },
      );
      break;
    case "install-vm":
      modal(
        "Install Colima",
        "<p>Install Colima and its dependencies using Homebrew. The VM starts separately.</p>" +
          warning(),
        "Install",
        () => perform({ op }, "runtime"),
      );
      break;
    case "vm":
      if (id === "status")
        dialogInfo("Runtime status", (await api({ op, action: id })).message);
      else
        modal(
          id === "start" ? "Start Bough VM?" : "Stop Bough VM?",
          id === "start"
            ? `<p>This may download a Linux VM and allocate disk space. Resize only when stopped.</p><label>Memory limit<select name="profile"><option value="">Keep existing · 1.5 GiB for new profiles</option><option value="eco">Eco · 1 GiB</option><option value="balanced">Balanced · 1.5 GiB</option><option value="standard">Standard · 2 GiB</option></select></label>` +
                warning()
            : "<p>This interrupts all services and agents using the Bough VM.</p>",
          id === "start" ? "Start VM" : "Stop VM",
          (f) => perform({ op, action: id, profile: f.profile }, "runtime"),
        );
      break;
  }
}
function fail(err) {
  if (dialog.open) $("#err").textContent = err.message;
  else notify(err.message);
}
$("#form").onsubmit = async (e) => {
  e.preventDefault();
  if (pending || !action) return;
  const f = Object.fromEntries(new FormData(e.target)),
    label = $("#submit").textContent;
  pending = true;
  $("#err").textContent = "";
  $("#submit").textContent = "Working…";
  for (const el of $("footer").children) el.disabled = true;
  $("#close").disabled = true;
  try {
    const next = await action(f);
    dialog.close();
    if (typeof next === "function") queueMicrotask(next);
  } catch (e) {
    fail(e);
  } finally {
    pending = false;
    $("#submit").textContent = label;
    for (const el of $("footer").children) el.disabled = false;
    $("#close").disabled = false;
  }
};
dialog.oncancel = (e) => {
  if (pending) e.preventDefault();
};
$("#cancel").onclick = $("#close").onclick = () => dialog.close();
$("#primary").onclick = () =>
  page === "storage"
    ? scanDisk()
    : page === "agents"
      ? agentForm()
      : ["runtime", "usage"].includes(page)
        ? refresh()
        : groveForm();
document.onclick = (e) => {
  const b = e.target.closest("[data-act]");
  if (b && !pending) handle(b.dataset.act).catch(fail);
};
$("#refresh").onclick = refresh;
$("#search").oninput = render;
document.onkeydown = (e) => {
  if (
    e.key === "/" &&
    !dialog.open &&
    ["library", "docs"].includes(page) &&
    document.activeElement.tagName !== "INPUT"
  ) {
    e.preventDefault();
    $(page === "docs" ? "#guideQuery" : "#search")?.focus();
  }
};
$("#close").innerHTML = icon("close", 19);
$("#chip").innerHTML = icon("runtime", 21);
$("#refresh").innerHTML = icon("refresh", 18);
$(".search label").innerHTML = icon("search", 18);
render();
document.addEventListener("DOMContentLoaded", refresh, { once: true });
fetch("/icons.json")
  .then((r) => r.json())
  .then((data) => {
    logos = data;
    if (state && ["services", "library"].includes(page)) render();
  })
  .catch(() => notify("Service icons unavailable."));
setInterval(() => {
  if (
    document.visibilityState === "visible" &&
    !dialog.open &&
    !pending &&
    ["services", "agents"].includes(page) &&
    !document.activeElement.closest("#content")
  )
    refresh();
}, 12000);
