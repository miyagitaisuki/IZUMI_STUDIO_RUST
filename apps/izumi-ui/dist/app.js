const invoke = window.__TAURI__?.core?.invoke;

function requireTauri(targetEl) {
  if (!invoke) {
    targetEl.textContent = "Tauri runtime not detected. Launch via Izumi Studio desktop app.";
    return false;
  }
  return true;
}

document.getElementById("btnRefreshHub").addEventListener("click", async () => {
  const box = document.getElementById("hubStatusBox");
  const bar = document.getElementById("vramBar");
  if (!requireTauri(box)) return;

  const hubUrl = document.getElementById("hubUrl").value;
  box.textContent = "Querying Hub...";
  try {
    const data = await invoke("cmd_hub_status", { hubUrl });
    const lease = data.gpu_lease
      ? `${data.gpu_lease.holder} (expires in ${data.gpu_lease.expires_in_sec}s)`
      : "IDLE (free)";
    const vram = data.vram?.available
      ? `${data.vram.gpu_name}: ${data.vram.used_mb}/${data.vram.total_mb} MB`
      : "nvidia-smi unavailable";
    box.textContent = `Hub: OK (uptime ${data.uptime_sec}s) | GPU Lease: ${lease} | VRAM: ${vram}`;
    if (data.vram?.available && data.vram.total_mb > 0) {
      const pct = Math.min(100, Math.round((data.vram.used_mb / data.vram.total_mb) * 100));
      bar.style.width = `${pct}%`;
    } else {
      bar.style.width = "0%";
    }
  } catch (err) {
    box.textContent = `Error: ${err}`;
    bar.style.width = "0%";
  }
});

document.getElementById("btnForceRelease").addEventListener("click", async () => {
  const box = document.getElementById("hubStatusBox");
  if (!requireTauri(box)) return;
  const hubUrl = document.getElementById("hubUrl").value;
  try {
    const res = await invoke("cmd_hub_force_release", { hubUrl });
    box.textContent = `Force Release result: ${JSON.stringify(res)}`;
  } catch (err) {
    box.textContent = `Force Release failed: ${err}`;
  }
});

document.getElementById("btnRunGate").addEventListener("click", async () => {
  const out = document.getElementById("gateOutput");
  if (!requireTauri(out)) return;
  const lessonDir = document.getElementById("lessonDir").value;
  const strict = document.getElementById("strictGate").checked;
  out.textContent = "Running Gate 2 & Gate 3...";
  try {
    const report = await invoke("cmd_run_gate", { lessonDir, strict });
    out.textContent = JSON.stringify(report, null, 2);
  } catch (err) {
    out.textContent = `Gate error: ${err}`;
  }
});

document.getElementById("btnVerifySync").addEventListener("click", async () => {
  const out = document.getElementById("gateOutput");
  if (!requireTauri(out)) return;
  const lessonDir = document.getElementById("lessonDir").value;
  out.textContent = "Verifying handoff.json SHA256...";
  try {
    const manifest = await invoke("cmd_verify_handoff", { lessonDir });
    out.textContent = `SHA256 OK (${manifest.files.length} files)\n` + JSON.stringify(manifest, null, 2);
  } catch (err) {
    out.textContent = `Verify failed: ${err}`;
  }
});

document.getElementById("btnExportTs").addEventListener("click", async () => {
  const out = document.getElementById("tsOutput");
  if (!requireTauri(out)) return;
  const outDir = document.getElementById("tsOutDir").value;
  try {
    out.textContent = await invoke("cmd_export_ts", { outDir });
  } catch (err) {
    out.textContent = `Export failed: ${err}`;
  }
});

document.getElementById("btnLoadJobs").addEventListener("click", async () => {
  const out = document.getElementById("jobsOutput");
  if (!requireTauri(out)) return;
  const dbPath = document.getElementById("dbPath").value;
  try {
    const jobs = await invoke("cmd_list_jobs", { dbPath, limit: 25 });
    out.textContent = JSON.stringify(jobs, null, 2);
  } catch (err) {
    out.textContent = `Load jobs failed: ${err}`;
  }
});
