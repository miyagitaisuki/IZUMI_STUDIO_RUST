"""Lightweight Web UI HTML for browsing assets, monitoring Budget Guard, and reviewing QC."""

import os

WEBUI_HTML = """<!doctype html>
<html lang="vi">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>imeji — Kho Ảnh Dùng Chung & Budget Guard</title>
  <style>
    :root {
      --bg: #0f172a; --panel: #1e293b; --border: #334155;
      --text: #f1f5f9; --muted: #94a3b8; --accent: #38bdf8;
      --ok: #22c55e; --warn: #f59e0b; --bad: #ef4444;
    }
    * { box-sizing: border-box; }
    body { margin: 0; font-family: system-ui, -apple-system, sans-serif; background: var(--bg); color: var(--text); }
    header { padding: 16px 24px; border-bottom: 1px solid var(--border); display: flex; flex-wrap: wrap; gap: 16px; align-items: center; justify-content: space-between; }
    h1 { margin: 0; font-size: 1.25rem; }
    .sub { color: var(--muted); font-size: 0.85rem; }
    main { max-width: 1200px; margin: 0 auto; padding: 20px 24px; }
    .card { background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 16px; margin-bottom: 20px; }
    .bar-bg { width: 100%; height: 12px; background: #0b1220; border-radius: 999px; overflow: hidden; margin: 10px 0; }
    .bar-fill { height: 100%; background: var(--ok); transition: width 0.25s; }
    .buckets { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 12px; margin-top: 12px; }
    .bucket { background: #0b1220; border: 1px solid var(--border); border-radius: 8px; padding: 10px 12px; font-size: 0.85rem; }
    .toolbar { display: flex; flex-wrap: wrap; gap: 10px; margin-bottom: 16px; }
    input, select, button { background: #0b1220; color: var(--text); border: 1px solid var(--border); border-radius: 8px; padding: 8px 12px; font-size: 0.9rem; }
    button { cursor: pointer; background: var(--accent); color: #0f172a; font-weight: 600; border: none; }
    button.approve { background: var(--ok); color: #052e16; }
    button.reject { background: var(--bad); color: #fff; }
    .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 16px; }
    .asset { background: var(--panel); border: 1px solid var(--border); border-radius: 10px; overflow: hidden; display: flex; flex-direction: column; }
    .thumb { height: 200px; background: repeating-conic-gradient(#1e293b 0% 25%, #0f172a 0% 50%) 50% / 16px 16px; display: flex; align-items: center; justify-content: center; }
    .thumb img { max-width: 100%; max-height: 100%; object-fit: contain; }
    .meta { padding: 10px 12px; font-size: 0.82rem; flex: 1; }
    .badge { display: inline-block; padding: 2px 8px; border-radius: 999px; font-size: 0.72rem; font-weight: 600; background: #334155; }
    .badge.approved { background: rgba(34, 197, 94, 0.2); color: #86efac; }
    .badge.pending { background: rgba(245, 158, 11, 0.2); color: #fcd34d; }
    .badge.rejected { background: rgba(239, 68, 68, 0.2); color: #fca5a5; }
    .actions { display: flex; gap: 8px; padding: 0 12px 12px; }
    .actions button { flex: 1; padding: 6px 8px; font-size: 0.8rem; }
  </style>
</head>
<body>
  <header>
    <div>
      <h1>imeji — Kho Tài Sản Hình Ảnh Dùng Chung</h1>
      <div class="sub">Sinh 1 lần – Dùng mọi nơi – Không lố credit (Port 8001)</div>
    </div>
    <div style="display:flex;gap:8px;align-items:center">
      <a href="__IMEJI_V2_URL__/" target="_blank" style="text-decoration:none;background:#334155;color:#f1f5f9;padding:8px 12px;border-radius:8px;font-size:0.9rem;font-weight:600">Thư Viện Âm Thanh (v2 :8002)</a>
      <button onclick="refreshAll()">Làm mới</button>
    </div>
  </header>
  <main>
    <section class="card">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap">
        <strong>Budget Guard (<span id="b-month">-</span>)</strong>
        <span id="b-summary">0 / 258,491 VNĐ (0%)</span>
      </div>
      <div class="bar-bg"><div id="b-bar" class="bar-fill" style="width:0%"></div></div>
      <div class="buckets" id="b-buckets"></div>
    </section>

    <section class="card" style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap">
      <div>
        <strong>Server &amp; Batch Control</strong>
        <div id="sys-summary" class="sub">Đang kiểm tra trạng thái server...</div>
      </div>
      <div style="display:flex;gap:8px;flex-wrap:wrap">
        <button onclick="scanFlow()">Quét Google Flow</button>
        <button onclick="collectBatch()">Thu hoạch Batch</button>
      </div>
    </section>

    <section class="card">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap;margin-bottom:10px">
        <strong>Workflow &amp; Engine Status</strong>
        <span id="eng-summary" class="sub">Đang tải thông số engine...</span>
      </div>
      <div class="buckets" style="margin-top:0">
        <div class="bucket"><strong>1. Resolve 0đ</strong><br/><span class="sub">Alias → Exact Hash → Smart-Crop → Semantic Cache</span></div>
        <div class="bucket"><strong>2. Batch -50%</strong><br/><span class="sub">Estimate Token → Budget Guard → Gemini Batch</span></div>
        <div class="bucket"><strong>3. Hậu kỳ &amp; Auto-QC</strong><br/><span class="sub">Tách nền (Chroma/rembg) → Căn chân 1432×2000 → WebP</span></div>
        <div class="bucket"><strong>4. Duyệt Web UI</strong><br/><span class="sub">Pending → Approve / Reject / Xóa → Phân phối OpenCut</span></div>
      </div>
    </section>

    <section class="toolbar">
      <input id="q-text" placeholder="Từ khóa / concept_id..." style="flex:1;min-width:180px" />
      <input id="q-tag" placeholder="Tag (vd: Izumi_beach, N5)..." />
      <select id="q-type">
        <option value="all">Tất cả loại</option>
        <option value="character_full">character_full (Izumi)</option>
        <option value="intro">intro (Google Flow)</option>
        <option value="outro">outro (Google Flow)</option>
        <option value="background">background (Google Flow)</option>
        <option value="illustration">illustration</option>
      </select>
      <select id="q-status">
        <option value="approved">approved</option>
        <option value="pending">pending</option>
        <option value="rejected">rejected</option>
        <option value="all">Tất cả trạng thái</option>
      </select>
      <button onclick="loadAssets()">Tìm kiếm</button>
    </section>

    <section class="grid" id="asset-grid"></section>
  </main>
  <script>
    const fmt = (n) => Number(n || 0).toLocaleString('vi-VN');
    async function loadBudget() {
      const r = await fetch('/v1/budget/status');
      const d = await r.json();
      document.getElementById('b-month').textContent = d.billing_month;
      document.getElementById('b-summary').textContent =
        `${fmt(d.used_vnd)} / ${fmt(d.hard_cap_vnd)} VNĐ (${d.percent_used}%)` + (d.blocked ? ' [LOCKED]' : '');
      const bar = document.getElementById('b-bar');
      bar.style.width = Math.min(100, d.percent_used) + '%';
      bar.style.background = d.blocked ? 'var(--bad)' : (d.warning_80_triggered ? 'var(--warn)' : 'var(--ok)');
      const box = document.getElementById('b-buckets');
      box.innerHTML = Object.entries(d.buckets || {}).map(([k, v]) =>
        `<div class="bucket"><strong>${k}</strong><br/>${fmt(v.used_vnd)} / ${fmt(v.cap_vnd)} VNĐ</div>`
      ).join('');
    }
    async function loadAssets() {
      const p = new URLSearchParams({ limit: '60' });
      const q = document.getElementById('q-text').value.trim();
      const t = document.getElementById('q-tag').value.trim();
      const tp = document.getElementById('q-type').value;
      const s = document.getElementById('q-status').value;
      if (q) p.set('query', q);
      if (t) p.set('tags', t);
      if (tp && tp !== 'all') p.set('asset_type', tp);
      if (s) p.set('qc_status', s);
      const r = await fetch('/v1/assets/search?' + p.toString());
      const d = await r.json();
      const grid = document.getElementById('asset-grid');
      if (!d.assets.length) {
        grid.innerHTML = '<div class="sub">Chưa có ảnh nào khớp bộ lọc.</div>';
        return;
      }
      grid.innerHTML = d.assets.map(a => `
        <div class="asset">
          <div class="thumb"><img src="/v1/assets/${a.asset_id}/file?format=webp" loading="lazy" /></div>
          <div class="meta">
            <div><span class="badge ${a.qc_status}">${a.qc_status}</span> <span class="badge">${a.asset_type}</span> <span class="sub">${a.aspect_ratio}${a.duration_ms ? ' · ' + (a.duration_ms/1000).toFixed(1) + 's' : ''}</span></div>
            <div style="margin-top:6px;font-weight:600">${a.concept_id}</div>
            <div class="sub">${a.variant_key} · ${a.style_preset}${a.media_relpath ? ` · <a href="/v1/assets/${a.asset_id}/file?format=video" target="_blank" style="color:var(--accent)">Mở Video</a>` : ''}</div>
          </div>
          <div class="actions">
            <button class="approve" onclick="review('${a.asset_id}','approve')">Approve</button>
            <button class="reject" onclick="review('${a.asset_id}','reject')">Reject</button>
            <button style="background:#475569;color:#fff" onclick="deleteAsset('${a.asset_id}')">Xóa</button>
          </div>
        </div>
      `).join('');
    }
    async function loadSystem() {
      const r = await fetch('/v1/system/status');
      const d = await r.json();
      const q = d.queue_counts || {};
      const keyTxt = d.gemini_key_loaded ? 'GEMINI_API_KEY: OK' : 'GEMINI_API_KEY: CHƯA NẠP';
      document.getElementById('sys-summary').textContent =
        `Port ${d.port} · ${keyTxt} · Queue: ${q.queued || 0} chờ gửi / ${q.submitted || 0} đang chạy / ${q.completed || 0} xong`;
      const rembgTxt = d.rembg_installed ? 'rembg: Sẵn sàng' : 'rembg: Dự phòng (chưa cài)';
      document.getElementById('eng-summary').textContent =
        `semantic_embeddings: ${d.embeddings_count || 0} vector (0đ) · Tách nền chính: ${d.default_bg_mode || 'chroma_green'} · ${rembgTxt}`;
    }
    async function collectBatch() {
      const r = await fetch('/v1/batch/collect', { method: 'POST' });
      const d = await r.json();
      alert(`Đã kiểm tra ${d.checked_jobs} job: hoàn tất ${d.completed}, đang chạy ${d.in_progress}, lỗi ${d.failed}`);
      await refreshAll();
    }
    async function scanFlow() {
      const r = await fetch('/v1/scenes/import', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ scan_inbox: true, qc_status: 'approved' })
      });
      const d = await r.json();
      alert(`Đã quét Google Flow (${d.inbox_dir}): nhập mới ${d.imported_count}, bỏ qua trùng ${d.skipped_existing}, lỗi ${(d.errors || []).length}`);
      await refreshAll();
    }
    async function deleteAsset(id) {
      if (!confirm('Xóa hẳn ảnh này khỏi kho và cơ sở dữ liệu?')) return;
      await fetch(`/v1/assets/${id}`, { method: 'DELETE' });
      await refreshAll();
    }
    async function review(id, action) {
      await fetch(`/v1/assets/${id}/review`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ action, reason: 'webui' })
      });
      await loadAssets();
    }
    async function refreshAll() { await Promise.all([loadBudget(), loadSystem(), loadAssets()]); }
    refreshAll();
  </script>
</body>
</html>
"""


def render_webui() -> str:
    """Điền địa chỉ dịch vụ anh em (IMEJI_V2_URL do Izumi cấp) vào trang."""
    v2 = (os.environ.get("IMEJI_V2_URL") or "http://127.0.0.1:8002").rstrip("/")
    return WEBUI_HTML.replace("__IMEJI_V2_URL__", v2)
