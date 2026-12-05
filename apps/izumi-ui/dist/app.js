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

// ---- 5. Custom Scenes Approval (TSX) ----
// Nhãn tiếng Việt cho từng trạng thái backend trả về (khớp TsxApprovalStatus trong src-tauri/src/main.rs).
const TSX_STATUS_LABEL = {
  unapproved: "Chưa duyệt",
  approved: "Đã duyệt (khớp hash)",
  changed_after_approval: "Đã bị sửa sau khi duyệt (lệch hash)",
  tsx_error: "Đang có lỗi TSX",
  nothing_to_approve: "Không có TSX để duyệt",
};

// Hash chỉ hiển thị 12 ký tự; giá trị đầy đủ vẫn gửi nguyên cho backend.
const shortHash = (h) => (h ? h.slice(0, 12) : "-");

// Lần xem trước gần nhất: { lessonDir, view }. Nút duyệt chỉ dùng hash của lần này.
let tsxPreview = null;

function tsxMessage(text) {
  const el = document.createElement("div");
  el.className = "tsx-msg";
  el.textContent = text;
  return el;
}

function renderTsx(lessonDir, view) {
  tsxPreview = { lessonDir, view };
  const box = document.getElementById("tsxStatus");
  const files = document.getElementById("tsxFiles");

  box.textContent = "";
  const badge = document.createElement("span");
  badge.className = "tsx-badge";
  badge.dataset.status = view.status;
  badge.textContent = TSX_STATUS_LABEL[view.status] ?? view.status;
  box.append(badge);
  if (view.message) box.append(tsxMessage(view.message));

  if (view.files.length === 0) {
    files.textContent = "Chưa có danh sách file.";
  } else {
    const lines = view.files.map((f) => `${shortHash(f.sha256)}  ${f.path}`);
    lines.push("", `Hash gộp (${view.files.length} file): ${shortHash(view.aggregate_sha256)}`);
    files.textContent = lines.join("\n");
  }

  // Chỉ bật khi gate TSX qua (có hash gộp) và chưa duyệt đúng bản này.
  document.getElementById("btnConfirmTsx").disabled = !(view.can_approve && view.aggregate_sha256);
}

document.getElementById("btnPreviewTsx").addEventListener("click", async () => {
  const box = document.getElementById("tsxStatus");
  if (!requireTauri(box)) return;
  const lessonDir = document.getElementById("lessonDir").value;
  document.getElementById("btnConfirmTsx").disabled = true;
  box.textContent = "Đang kiểm tra TSX (gate Coder + tsc)...";
  try {
    const view = await invoke("preview_tsx_approval", { lessonDir });
    renderTsx(lessonDir, view);
  } catch (err) {
    tsxPreview = null;
    box.textContent = `Lỗi: ${err}`;
    document.getElementById("tsxFiles").textContent = "Chưa có danh sách file.";
  }
});

document.getElementById("btnConfirmTsx").addEventListener("click", async () => {
  const box = document.getElementById("tsxStatus");
  if (!requireTauri(box) || !tsxPreview?.view.can_approve) return;
  const { lessonDir, view } = tsxPreview;
  const ok = window.confirm(
    `Duyệt ${view.files.length} file TSX (hash gộp ${shortHash(view.aggregate_sha256)})?\n` +
      "Sau khi duyệt, mọi sửa TSX sẽ bị gate chặn cho đến khi duyệt lại."
  );
  if (!ok) return;

  document.getElementById("btnConfirmTsx").disabled = true;
  try {
    const result = await invoke("confirm_tsx_approval", {
      lessonDir,
      expectedDigest: view.aggregate_sha256,
    });
    renderTsx(lessonDir, result);
    box.append(tsxMessage("Đã ghi build/.approved_tsx_hash."));
  } catch (err) {
    tsxPreview = null;
    box.textContent = `Không duyệt được: ${err}`;
    box.append(tsxMessage("Bấm \"Xem trạng thái TSX\" để kiểm tra lại."));
  }
});
