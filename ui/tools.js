// Data is retained in this tab only. A scan never selects a group automatically.
const sizeLabel = (bytes) => {
  const i = Math.min(4, Math.floor(Math.log2(Math.max(1, bytes)) / 10));
  return (
    (bytes / 1024 ** i).toFixed(i ? 1 : 0) +
    " " +
    ["B", "KiB", "MiB", "GiB", "TiB"][i]
  );
};
let scan,
  scanning = false,
  deep = false,
  outcome = "";
const selected = new Set();
const sumBytes = (rows) => rows.reduce((n, row) => n + row.bytes, 0);
const chosen = () => scan.groups.filter((g) => selected.has(g.id) && !g.review);
function storagePanel() {
  const { total, free } = state.disk;
  const used = (((total - free) / total) * 100).toFixed(1);
  const header = `<div class="panel diskSummary"><div class="row"><h3>${sizeLabel(free * 1024)} free</h3>
    <span>${used}% used of ${sizeLabel(total * 1024)}</span></div>
    <div class="gauge"><div style="width:${used}%"></div></div>
    <p>Scan user folders for old downloads, app caches and diagnostic logs. Files stay in place until you review and confirm. Unknown hidden files, system folders and Bough data are excluded.</p>
    <label class="depth"><input type="checkbox" id="depth" ${deep ? "checked" : ""} ${scanning ? "disabled" : ""}> Detailed inventory of view-only folders</label></div>`;
  if (scanning)
    return (
      header +
      '<p role="status">Checking local cache folders…</p>' +
      skeleton("services")
    );
  if (!scan)
    return (
      header +
      `<div class="panel"><h3>${outcome ? "Cleanup summary" : "What qualifies?"}</h3>
    <p>${esc(outcome || "Only recognized caches and logs last modified at least 30 days ago qualify. Close affected apps and builds first. Removing caches can require new downloads and affect offline builds.")}</p>
    <a href="#docs/storage">Read the cleanup guide →</a></div>`
    );
  const candidates = scan.groups.filter((g) => !g.review);
  const review = scan.groups.filter((g) => g.review);
  const partial = scan.groups.some((g) => g.skipped || g.partial);
  const entries = scan.groups.reduce((n, g) => n + g.visited, 0);
  const row = (g) => `<div class="diskRow"><div class="row">
    <label>${g.review ? icon("drive") : `<input type="checkbox" data-group="${g.id}" ${selected.has(g.id) ? "checked" : ""} ${g.count ? "" : "disabled"}>`}
    <span><strong>${esc(g.title)}</strong><small>${g.review ? "View only" : g.count.toLocaleString() + " eligible files"}${g.partial ? " · scan limit reached" : ""}${g.skipped ? " · " + g.skipped + " skipped" : ""}</small></span></label>
    <strong>${g.partial ? "≥ " : ""}${sizeLabel(g.bytes)}</strong></div>
    <details><summary>${esc(g.path)}</summary>${g.examples.length ? "<p>Largest eligible files</p>" + g.examples.map((x) => `<small>${esc(x.path)} · ${sizeLabel(x.bytes)}</small>`).join("") : "<p>Folder location only. No individual files listed.</p>"}</details></div>`;
  return (
    header +
    `<div class="panel"><div class="row"><h3>Eligible caches and logs · ${sizeLabel(sumBytes(candidates))}</h3>
    <small>${entries.toLocaleString()} entries · ${scan.deep ? "Detailed" : "Quick"} · ${scan.ms} ms</small></div>
    <p>Estimated file sizes. Removing these caches can slow the next build or prevent offline installs. Close affected apps, emulators and builds. Old diagnostic logs may still be useful.</p>
    ${
      candidates
        .filter((g) => g.count)
        .map(row)
        .join("") || "<p>No eligible files found.</p>"
    }
    ${
      candidates.some((g) => !g.count)
        ? '<details class="noCache"><summary>Folders without eligible files</summary>' +
          candidates
            .filter((g) => !g.count)
            .map(row)
            .join("") +
          "</details>"
        : ""
    }
    <div class="row diskReview"><strong id="selectionSize"></strong><button id="reviewDisk" class="primary" disabled>Review selection</button></div></div>
    ${review.length ? '<div class="panel"><h3>Other storage · view only</h3><p>Eligible cache files and logs appear separately above. Device disks, snapshots, user files and backups are protected. Folder totals can overlap with eligible files.</p>' + review.map(row).join("") + "</div>" : ""}
    <p class="footnote">${partial ? "Some entries were skipped or capped. " : ""}Logical sizes can differ from space on disk. This is a partial inventory of user folders. <a href="#docs/storage">How the scan works</a></p>`
  );
}
function wireStorage() {
  const primary = $("#primary");
  primary.disabled = scanning;
  primary.innerHTML =
    icon("search") +
    (scanning ? "Scanning…" : scan ? "Scan again" : "Scan disk");
  $("#depth").onchange = (e) => {
    deep = e.target.checked;
  };
  if (!scan || scanning) return;
  function update() {
    $("#selectionSize").textContent =
      sizeLabel(sumBytes(chosen())) + " selected";
    $("#reviewDisk").disabled = !selected.size;
  }
  update();
  for (const input of document.querySelectorAll("[data-group]")) {
    input.onchange = () => {
      if (input.checked) selected.add(+input.dataset.group);
      else selected.delete(+input.dataset.group);
      update();
    };
  }
  $("#reviewDisk").onclick = () => {
    const groups = chosen(),
      token = scan.token;
    const trash = state.os === "windows" ? "Recycle Bin" : "Trash";
    modal(
      "Review cleanup",
      `<p>Move ${groups.reduce((n, g) => n + g.count, 0)} files (${sizeLabel(sumBytes(groups))}) to ${trash}?</p>
      ${groups.map((g) => `<p><b>${esc(g.title)}</b> · ${sizeLabel(g.bytes)}</p>`).join("")}
      <p>Only unchanged files from this scan will be moved. You may need to download them again. Space is reclaimed after you remove the items from ${trash}.</p>
      <label><input type="checkbox" name="confirmed" required> I reviewed the selected caches and logs and closed the affected apps.</label>`,
      "Move to " + trash,
      async (f) => {
        const r = await api({
          op: "disk_trash",
          token,
          confirmed: !!f.confirmed,
          groups: groups.map((g) => g.id),
        });
        scan = null;
        selected.clear();
        outcome = `${r.moved} files moved to ${trash} (${sizeLabel(r.bytes)}). ${r.skipped} changed or unavailable files skipped. Review ${trash} before removing anything permanently.`;
        render();
        await refresh();
      },
    );
  };
}
async function scanDisk() {
  if (scanning) return;
  scanning = true;
  selected.clear();
  scan = null;
  outcome = "";
  render();
  try {
    scan = await api({ op: "disk_scan", deep });
  } catch (e) {
    outcome = e.message;
  } finally {
    scanning = false;
    if (page === "storage") render();
  }
}

function openLogs(id, name) {
  modal(
    name + " logs",
    `<div class="logTools">
    <input type="search" id="logQuery" placeholder="Search recent logs…" aria-label="Search recent logs">
    <select id="logLevel" aria-label="Level"><option value="">All levels</option><option>Error</option><option>Warn</option><option>Info</option><option>Debug</option><option>Other</option></select>
    <button type="button" id="logFollow">Pause</button><button type="button" id="logRefresh">Refresh</button></div>
    <div id="logBody" tabindex="0" aria-label="Recent log lines"><div class="logEmpty">Reading logs…</div></div>
    <div class="logFooter"><small id="logStatus" role="status"></small><button type="button" id="logCopy">Copy</button><button type="button" id="logSave">Download</button></div>`,
  );
  dialog.classList.add("logDialog");
  const body = $("#logBody"),
    query = $("#logQuery"),
    level = $("#logLevel");
  let lines = [],
    shown = [],
    paused = false,
    running = false,
    last = "",
    error = "";
  const label = (s) =>
    /\b(error|err|fatal|panic|exception|critical)\b/i.test(s)
      ? "Error"
      : /\b(warn|warning)\b/i.test(s)
        ? "Warn"
        : /\b(debug|trace)\b/i.test(s)
          ? "Debug"
          : /\b(info|log|notice)\b/i.test(s)
            ? "Info"
            : "Other";
  function draw() {
    if (!body.isConnected) return;
    const term = query.value.toLowerCase();
    const follow = body.scrollTop + body.clientHeight >= body.scrollHeight - 30;
    const top = body.scrollTop;
    shown = lines.filter(
      (l) =>
        (!level.value || l.level === level.value) &&
        l.text.toLowerCase().includes(term),
    );
    body.innerHTML =
      shown
        .map(
          (l) =>
            `<div class="logLine"><span>${l.i}</span><b class="level${l.level}">${l.level}</b><code>${esc(l.text)}</code></div>`,
        )
        .join("") ||
      `<div class="logEmpty">${lines.length ? "No matching lines" : "No logs yet"}</div>`;
    body.scrollTop = follow && !term ? body.scrollHeight : top;
    $("#logStatus").textContent =
      error ||
      `${shown.length} of ${lines.length} lines · ${paused ? "Paused" : "Live · 5s"} · ${last}`;
    $("#logCopy").disabled = $("#logSave").disabled = !shown.length;
  }
  async function read() {
    if (running || document.hidden || !body.isConnected) return;
    running = true;
    try {
      const result = await api({ op: "logs", id });
      const raw = result.message.replace(/\x1b\[[0-9;]*m/g, "").trimEnd();
      lines = raw
        ? raw
            .split(/\r?\n/)
            .slice(-300)
            .map((text, i) => ({ text, i: i + 1, level: label(text) }))
        : [];
      error = "";
      last = new Date().toLocaleTimeString();
    } catch (e) {
      error = e.message;
    } finally {
      running = false;
      draw();
    }
  }
  query.oninput = level.onchange = draw;
  $("#logRefresh").onclick = read;
  $("#logFollow").onclick = (e) => {
    paused = !paused;
    e.currentTarget.textContent = paused ? "Resume" : "Pause";
    draw();
    if (!paused) read();
  };
  const output = () => shown.map((l) => l.text).join("\n");
  $("#logCopy").onclick = async () => {
    try {
      await navigator.clipboard.writeText(output());
      $("#logStatus").textContent = "Filtered lines copied";
    } catch {
      $("#logStatus").textContent = "Select text to copy manually.";
    }
  };
  $("#logSave").onclick = () => {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([output()], { type: "text/plain" }));
    a.download = name + ".log";
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  };
  const timer = setInterval(() => {
    if (!paused) read();
  }, 5000);
  dialog.addEventListener(
    "close",
    () => {
      clearInterval(timer);
      dialog.classList.remove("logDialog");
    },
    { once: true },
  );
  read();
}
