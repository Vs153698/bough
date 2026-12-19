// A rolling sample window lives only in this tab. No daemon or metrics database.
const usageHistory = [];
let usageRunning = false,
  usagePaused = false,
  scope = "all",
  metricError = "";
const cpuLabel = (v) => v.toFixed(2) + "%";
const ramLabel = (v) =>
  v >= 1024 ? (v / 1024).toFixed(2) + " GiB" : v.toFixed(1) + " MiB";
const sourceLabel = {
  native: "Native",
  agent: "Agent session",

  colima: "Linux",
};
function eligible(r) {
  return scope === "all" || scope === r.source || scope === "nest:" + r.nest;
}
function chart(series, key, small = false) {
  const w = small ? 124 : 420,
    h = small ? 36 : 100;
  const limit =
    Math.max(key === "cpu" ? 1 : 4, ...series.filter((v) => v != null)) * 1.12;
  const color = key === "cpu" ? "#188361" : "#426fcc";
  const x = (i) =>
    4 +
    (w - 8) * (1 - (series.length - 1 - i) / Math.max(1, series.length - 1));
  const y = (v) => h - 4 - ((h - 8) * v) / limit;
  let segments = "",
    track = [];
  const draw = () => {
    if (!track.length) return;
    const [[start]] = track;
    const [end, top] = track.at(-1);
    const line = track.map((p) => p.join(",")).join(" ");
    segments +=
      '<polygon fill="' +
      color +
      '" fill-opacity=".09" points="' +
      start +
      "," +
      (h - 4) +
      " " +
      line +
      " " +
      end +
      "," +
      (h - 4) +
      '"/><polyline stroke="' +
      color +
      '" stroke-width="2" stroke-linejoin="round" fill="none" points="' +
      line +
      '"/><circle fill="' +
      color +
      '" cx="' +
      end +
      '" cy="' +
      top +
      '" r="3"/>';
    track = [];
  };
  series.forEach((v, i) => {
    if (v == null) draw();
    else track.push([x(i), y(v)]);
  });
  draw();
  const grid = small
    ? ""
    : [0.1, 0.55, 0.96]
        .map(
          (f) =>
            `<path d="M0 ${h * f} H${w}" stroke="#e4e9e6" stroke-dasharray="4 4"/>`,
        )
        .join("");
  return `<svg class="plot" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" aria-hidden="true">${grid}${segments}</svg>`;
}
let intervalMs = 5000,
  automaticRate = true;
function usage() {
  return `<div class="row usageBar"><span id="sampleTime">Reading local usage…</span><div class="item"><select aria-label="Show workloads" id="scope">${[
    ["all", "All workloads"],
    ["native", "Native"],
    ["agent", "Agent sessions"],
    ["colima", "Linux"],
    ...nestNames().map((v) => ["nest:" + v, v]),
  ]
    .map(
      ([v, name]) =>
        `<option value="${esc(v)}" ${v === scope ? "selected" : ""}>${esc(name)}</option>`,
    )
    .join(
      "",
    )}</select><select id="sampleRate" aria-label="Refresh interval"><option value="auto" ${automaticRate ? "selected" : ""}>Auto · ${intervalMs / 1000}s</option>${[5, 15, 30].map((n) => `<option value="${n}" ${!automaticRate && intervalMs === n * 1000 ? "selected" : ""}>${n}s</option>`).join("")}</select>${button("pause", usagePaused ? "Resume" : "Pause")}</div></div><div id="samples"></div>`;
}
function hostPanel(host) {
  if (!host) return "";
  const fmt = (n) => (Number.isFinite(n) ? ramLabel(n) : "Unavailable");
  const sys = host.system;
  return `<article class="panel hostLedger"><div class="row"><h3>Mac memory</h3><small>${sys ? "Pressure · " + esc(sys.pressure) : "System reading unavailable"}</small></div>
  <div class="hostCells">${[
    ["Mac used · estimate", fmt(sys?.usedEstimateMiB)],
    ["Bough footprint", fmt(host.attributedMiB)],
    ["Dashboard tree", fmt(host.dashboardTreeMiB)],
    ["Native services", fmt(host.nativeMiB)],
    ["Agent trees", fmt(host.agentTreesMiB)],
    ["VM · " + host.vmState, fmt(host.vmMiB)],
  ]
    .map(
      ([label, value]) =>
        `<div><small>${esc(label)}</small><b>${value}</b></div>`,
    )
    .join("")}</div>
  <small>${host.complete ? "The Mac estimate includes Bough and other apps. The VM includes Linux workloads." : "Partial reading · Bough total withheld until all host processes are verified."} Swap ${fmt(sys?.swapMiB)} · Compressed ${fmt(sys?.compressedMiB)}</small></article>`;
}
function drawUsage() {
  if (page !== "usage" || !$("#samples")) return;
  const last = usageHistory.at(-1);
  if (!last) {
    $("#sampleTime").textContent =
      metricError || (usagePaused ? "Paused" : "Reading local usage…");
    const loading = !metricError && !usagePaused;
    $("#samples").setAttribute("aria-busy", String(loading));
    $("#samples").innerHTML = loading ? skeleton("usage") : "";
    return;
  }
  $("#samples").setAttribute("aria-busy", "false");
  const rows = last.rows.filter(eligible).sort((a, b) => b.memory - a.memory);
  $("#sampleTime").textContent =
    (usagePaused ? "Paused" : "Sampled") +
    " at " +
    new Date(last.timestamp).toLocaleTimeString() +
    " · " +
    rows.length +
    " workloads";
  const summary = (metric, label, format) => {
    const series = usageHistory.map((t) =>
      t.rows.filter(eligible).reduce((sum, row) => sum + row[metric], 0),
    );
    const elapsed = Math.round(
      (last.timestamp - usageHistory[0].timestamp) / 1000,
    );
    return `<article class="panel trend"><div class="row"><h3>${label}</h3><small>Peak ${format(Math.max(...series))}</small></div><strong>${format(series.at(-1))}</strong>${chart(series, metric)}<div class="row"><small>${elapsed ? "Past " + elapsed + "s" : "First sample"}</small><small>Latest</small></div></article>`;
  };
  const cell = (row, key, format) => {
    const series = usageHistory.map(
      (t) => t.rows.find((r) => r.id === row.id)?.[key],
    );
    const values = series.filter((v) => v != null);
    return `<div class="metric" title="Peak ${format(Math.max(...values))}"><b>${format(row[key])}</b>${chart(series, key, true)}</div>`;
  };
  const body = rows
    .map(
      (row) =>
        `<div class="reading"><div class="item">${icon(row.source === "agent" ? "agents" : row.source === "native" ? "monitor" : "box", 18)}<div><b>${esc(row.name)}</b><small>${esc(row.nest || sourceLabel[row.source])}${row.sleeping ? " · Sleeping" : ""}</small></div></div>${cell(row, "cpu", cpuLabel)}${cell(row, "memory", ramLabel)}</div>`,
    )
    .join("");
  const errors = [...last.errors, metricError].filter(Boolean);
  $("#samples").innerHTML =
    (errors.length
      ? `<p class="warning">${esc(errors.join(" · "))}. Totals may be incomplete.</p>`
      : "") +
    hostPanel(last.host) +
    `<div class="trends">${summary("cpu", "Workload CPU", cpuLabel)}${summary("memory", "Workload memory", ramLabel)}</div>
 <div class="panel readings"><div class="reading"><b>Workload</b><b>CPU</b><b>Memory</b></div>${body || empty("No matching workloads", "Start a service or launch an agent to see usage.", "services", "Groves")}</div>
 <p class="footnote">Workload charts use Linux working sets and native RSS. Shared pages may repeat. Mac footprint counts each host PID once, including the dashboard server. Browser tabs are included only in the Mac estimate. Filters apply to workload charts.</p>`;
}
async function sample() {
  const agentsOnly = page === "agents";
  if (
    (agentsOnly && !state?.agents.some((a) => a.running)) ||
    !["usage", "agents"].includes(page) ||
    usageRunning ||
    (page === "usage" && usagePaused) ||
    document.hidden
  )
    return;
  usageRunning = true;
  try {
    const data = await api({ op: agentsOnly ? "agent_stats" : "stats" });
    for (const el of document.querySelectorAll("[data-pid]")) {
      const row = data.rows.find(
        (r) => r.source === "agent" && r.pid === Number(el.dataset.pid),
      );
      if (row || el.querySelector(".skeleton"))
        el.textContent = row
          ? cpuLabel(row.cpu) + " CPU · " + ramLabel(row.memory) + " memory"
          : "Reading unavailable";
    }
    if (agentsOnly) return;
    usageHistory.push({ ...data, timestamp: Date.now() });
    if (automaticRate) setRate("auto");
    if (usageHistory.length > 60) usageHistory.shift();
    metricError = "";
  } catch (e) {
    if (agentsOnly) {
      for (const el of document.querySelectorAll("[data-pid] .skeleton"))
        el.parentElement.textContent = "Reading unavailable";
    } else metricError = e.message;
  } finally {
    usageRunning = false;
    drawUsage();
    if (agentsOnly && page === "usage") sample();
  }
}
function setRate(value) {
  automaticRate = value === "auto";
  const pressure = usageHistory.at(-1)?.host?.system?.pressure;
  const next = automaticRate
    ? pressure === "critical"
      ? 30000
      : pressure === "warning"
        ? 15000
        : 5000
    : Number(value) * 1000;
  if (next === intervalMs) return;
  intervalMs = next;
  clearInterval(usageTimer);
  usageTimer = setInterval(sample, intervalMs);
  const auto = document.querySelector('#sampleRate option[value="auto"]');
  if (auto) auto.textContent = "Auto · " + intervalMs / 1000 + "s";
}
document.addEventListener("change", (e) => {
  if (e.target.id === "sampleRate") {
    setRate(e.target.value);
  }
  if (e.target.id === "scope") {
    scope = e.target.value;
    drawUsage();
  }
});
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) sample();
});
let usageTimer = setInterval(sample, intervalMs);
