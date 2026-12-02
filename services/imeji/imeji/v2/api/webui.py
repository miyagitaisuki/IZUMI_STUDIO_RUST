"""Lightweight Headless-friendly Web UI for IMEJI v2 Audio Library & Generation Studio."""

from __future__ import annotations

import os

AUDIO_WEBUI_HTML = """<!doctype html>
<html lang="vi">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>imeji — Thư Viện &amp; Studio Âm Thanh (v2)</title>
  <style>
    :root {
      --bg: #0b1120; --panel: #162033; --panel-2: #0f172a; --border: #2c3b57;
      --text: #f1f5f9; --muted: #94a3b8; --accent: #38bdf8; --accent-2: #818cf8;
      --ok: #22c55e; --warn: #f59e0b; --bad: #ef4444;
    }
    * { box-sizing: border-box; }
    body { margin: 0; font-family: system-ui, -apple-system, sans-serif; background: var(--bg); color: var(--text); }
    header {
      padding: 16px 24px; border-bottom: 1px solid var(--border);
      display: flex; flex-wrap: wrap; gap: 14px; align-items: center; justify-content: space-between;
      background: var(--panel-2);
    }
    h1 { margin: 0; font-size: 1.25rem; }
    .sub { color: var(--muted); font-size: 0.85rem; }
    main { max-width: 1240px; margin: 0 auto; padding: 20px 24px; }
    .card { background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 16px; margin-bottom: 18px; }
    .row { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }
    .grid-form { display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr)); gap: 10px; margin-top: 10px; }
    label { display: flex; flex-direction: column; gap: 4px; font-size: 0.8rem; color: var(--muted); }
    input, select, textarea, button {
      background: var(--panel-2); color: var(--text); border: 1px solid var(--border);
      border-radius: 8px; padding: 8px 11px; font-size: 0.9rem; font-family: inherit;
    }
    button { cursor: pointer; background: var(--accent); color: #0b1120; font-weight: 600; border: none; }
    button.secondary { background: #334155; color: var(--text); }
    button.danger { background: var(--bad); color: #fff; }
    a.btn-link {
      text-decoration: none; background: #334155; color: var(--text);
      padding: 8px 12px; border-radius: 8px; font-size: 0.86rem; font-weight: 600;
    }
    .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); gap: 16px; }
    .audio-card {
      background: var(--panel); border: 1px solid var(--border); border-radius: 12px;
      overflow: hidden; display: flex; flex-direction: column;
    }
    .wave-box {
      height: 76px; background: #121620; border-bottom: 1px solid var(--border);
      display: flex; align-items: center; justify-content: center; overflow: hidden;
    }
    .wave-box img { width: 100%; height: 100%; object-fit: cover; }
    .meta { padding: 12px; font-size: 0.84rem; flex: 1; display: flex; flex-direction: column; gap: 6px; }
    .badge { display: inline-block; padding: 2px 8px; border-radius: 999px; font-size: 0.72rem; font-weight: 600; background: #334155; }
    .badge.music { background: rgba(129, 140, 248, 0.22); color: #c7d2fe; }
    .badge.sfx { background: rgba(56, 189, 248, 0.22); color: #bae6fd; }
    .badge.loop { background: rgba(34, 197, 94, 0.2); color: #86efac; }
    audio { width: 100%; height: 36px; margin-top: 4px; }
    .actions { display: flex; gap: 8px; padding: 0 12px 12px; }
    .actions button { flex: 1; padding: 6px 8px; font-size: 0.8rem; }
    #gen-status { margin-top: 10px; font-size: 0.86rem; color: var(--accent); min-height: 20px; }
  </style>
</head>
<body>
  <header>
    <div>
      <h1>imeji — Thư Viện &amp; Studio Âm Thanh (v2)</h1>
      <div class="sub">RX 6600 8GB · ACE-Step 1.5 Vulkan / DSP Synth / AudioLDM2 (Port 8002)</div>
    </div>
    <div class="row">
      <a class="btn-link" href="__IMEJI_URL__/" target="_blank">Kho Ảnh (v1 :8001)</a>
      <button class="secondary" onclick="unloadVram()">Giải phóng VRAM</button>
      <button onclick="refreshAll()">Làm mới</button>
    </div>
  </header>

  <main>
    <section class="card row" style="justify-content:space-between">
      <div>
        <strong>Trạng thái Engine &amp; RX 6600 VRAM</strong>
        <div id="sys-info" class="sub">Đang tải...</div>
      </div>
      <div id="queue-info" class="sub">Queue: -</div>
    </section>

    <section class="card">
      <strong>Tạo Sound Effect (SFX)</strong>
      <div class="sub" style="margin-top:4px">Nhạc nền (BGM) chính thức dùng Google Lyria (<code>assets/audio/bgm/lyria_*.mp3</code>); AI âm thanh chỉ dùng để tạo SFX.</div>
      <div class="grid-form">
        <label>Loại
          <select id="g-task" onchange="syncTaskDefaults()">
            <option value="sfx" selected>Hiệu ứng (SFX)</option>
          </select>
        </label>
        <label>Style Preset
          <select id="g-preset"><option value="">(Mặc định)</option></select>
        </label>
        <label>Provider
          <select id="g-provider">
            <option value="">Tự động theo cấu hình</option>
            <option value="dsp_synth">dsp_synth (0 VRAM SFX)</option>
            <option value="audioldm2_local">audioldm2_local (AI SFX)</option>
          </select>
        </label>
        <label>Thời lượng (giây, tối đa 90s)
          <input id="g-dur" type="number" step="0.5" min="0.2" max="90" value="1.5" />
        </label>
        <label>Định dạng
          <select id="g-fmt">
            <option value="ogg">OGG Vorbis</option>
            <option value="wav">WAV PCM-16</option>
          </select>
        </label>
      </div>
      <div style="margin-top:10px;display:flex;gap:10px;flex-wrap:wrap">
        <input id="g-prompt" placeholder="Mô tả sound effect (tiếng Anh chuẩn nhất, vd: soft UI pop chime, camera shutter click)..." style="flex:1;min-width:260px" />
        <label style="flex-direction:row;align-items:center;gap:6px;color:var(--text)">
          <input id="g-loop" type="checkbox" /> Loop liền mạch
        </label>
        <button id="g-btn" onclick="generateAudio()">Tạo SFX</button>
      </div>
      <div id="gen-status"></div>
    </section>

    <section class="card">
      <div class="row">
        <input id="q-text" placeholder="Tìm theo prompt, preset, asset_id..." style="flex:1;min-width:200px" />
        <input id="q-tag" placeholder="Tag (vd: bgm, ui, N5)..." />
        <select id="q-kind">
          <option value="all">Tất cả loại (SFX + Music)</option>
          <option value="music">Chỉ Music / BGM</option>
          <option value="sfx">Chỉ SFX</option>
        </select>
        <select id="q-loop">
          <option value="">Tất cả Loop</option>
          <option value="true">Chỉ Loopable</option>
        </select>
        <button onclick="loadAudioLibrary()">Tìm kiếm</button>
      </div>
    </section>

    <section class="grid" id="audio-grid"></section>
  </main>

  <script>
    let audioPresets = [];

    async function loadSystem() {
      const r = await fetch('/system/health');
      const d = await r.json();
      const active = d.active_gpu_provider || 'idle (0 MB VRAM)';
      document.getElementById('sys-info').textContent =
        `Profile: ${d.hardware_profile} · GPU đang nạp: ${active} · Idle TTL: ${d.idle_unload_ttl_sec}s`;
      document.getElementById('queue-info').textContent =
        `Queue: ${d.queue_depth} / ${d.queue_max}`;
      audioPresets = d.audio_presets || [];
      const sel = document.getElementById('g-preset');
      const cur = sel.value;
      sel.innerHTML = '<option value="">(Mặc định)</option>' +
        audioPresets.map(p => `<option value="${p}">${p}</option>`).join('');
      if (cur && audioPresets.includes(cur)) sel.value = cur;
    }

    function syncTaskDefaults() {
      const dur = document.getElementById('g-dur');
      const loop = document.getElementById('g-loop');
      dur.min = '0.2'; dur.max = '90'; dur.value = '1.5';
      loop.checked = false;
    }

    async function loadAudioLibrary() {
      const p = new URLSearchParams({ limit: '60' });
      const q = document.getElementById('q-text').value.trim();
      const tag = document.getElementById('q-tag').value.trim();
      const kind = document.getElementById('q-kind').value;
      const loop = document.getElementById('q-loop').value;
      if (q) p.set('query', q);
      if (tag) p.set('tag', tag);
      if (kind && kind !== 'all') p.set('kind', kind);
      if (loop) p.set('loopable', loop);

      const r = await fetch('/audio?' + p.toString());
      const d = await r.json();
      const grid = document.getElementById('audio-grid');
      if (!d.assets || !d.assets.length) {
        grid.innerHTML = '<div class="sub">Chưa có file âm thanh nào trong thư viện.</div>';
        return;
      }
      audioMap = {};
      d.assets.forEach(a => { audioMap[a.asset_id] = a; });
      grid.innerHTML = d.assets.map(a => {
        const dur = ((a.duration_ms || 0) / 1000).toFixed(2) + 's';
        const sr = a.sample_rate ? `${(a.sample_rate / 1000).toFixed(1)}kHz` : '';
        const ch = a.channels === 2 ? 'Stereo' : 'Mono';
        const tags = (a.tags || []).map(t => `<span class="badge">${t}</span>`).join(' ');
        return `
          <div class="audio-card">
            <div class="wave-box">
              <img src="/audio/${a.asset_id}?waveform=true" loading="lazy" alt="waveform" />
            </div>
            <div class="meta">
              <div>
                <span class="badge ${a.asset_kind}">${a.asset_kind}</span>
                ${a.loopable ? '<span class="badge loop">loop</span>' : ''}
                <span class="sub">${dur} · ${sr} · ${ch} · ${a.format.toUpperCase()}</span>
              </div>
              <div style="font-weight:600">${a.prompt}</div>
              <div class="sub">ID: ${a.asset_id} · Provider: ${a.provider}${a.style_preset ? ' · ' + a.style_preset : ''}</div>
              <div>${tags}</div>
              <audio controls preload="none" src="/audio/${a.asset_id}"></audio>
            </div>
            <div class="actions">
              <button class="secondary" onclick="regenerateAudio('${a.asset_id}')">Tạo lại</button>
              <button class="secondary" onclick="copyText('${a.file_relpath}')">Copy Path</button>
              <button class="danger" onclick="deleteAudio('${a.asset_id}')">Xóa</button>
            </div>
          </div>
        `;
      }).join('');
    }

    let audioMap = {};
    async function regenerateAudio(assetId) {
      const a = audioMap[assetId];
      if (!a) return;
      const isSfx = a.asset_kind === 'sfx';
      if (!isSfx) {
        document.getElementById('gen-status').textContent =
          'BGM chính thức dùng Google Lyria; AI âm thanh chỉ dùng tạo SFX.';
        return;
      }
      const body = {
        prompt: a.prompt,
        duration_sec: Math.min(90, Math.max(0.2, (a.duration_ms || 3000) / 1000)),
        format: a.format || 'ogg',
        seed: Math.floor(Math.random() * 2000000000),
        use_cache: false,
        wait: true
      };
      if (a.style_preset) body.style_preset = a.style_preset;
      if (a.provider) body.provider = a.provider;
      const st = document.getElementById('gen-status');
      st.textContent = `Đang tạo lại ${(a.asset_kind || 'audio').toUpperCase()} với seed mới...`;
      const r = await fetch('/audio/sfx', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body)
      });
      const d = await r.json();
      if (!r.ok) {
        st.textContent = `Lỗi: ${d.detail || JSON.stringify(d)}`;
        return;
      }
      if (d.status === 'completed') {
        st.textContent = `Đã tạo lại xong: ${d.asset_id}`;
        await refreshAll();
        return;
      }
      if (d.job_id) {
        st.textContent = `Đã xếp hàng tạo lại ${d.job_id}, đang render...`;
        pollJob(d.job_id);
      }
    }

    async function generateAudio() {
      const task = document.getElementById('g-task').value;
      const prompt = document.getElementById('g-prompt').value.trim();
      if (!prompt) { alert('Vui lòng nhập mô tả âm thanh.'); return; }

      const body = {
        prompt,
        duration_sec: Number(document.getElementById('g-dur').value),
        format: document.getElementById('g-fmt').value,
        wait: task === 'sfx'
      };
      const preset = document.getElementById('g-preset').value;
      const prov = document.getElementById('g-provider').value;
      if (preset) body.style_preset = preset;
      if (prov) body.provider = prov;

      const st = document.getElementById('gen-status');
      st.textContent = 'Đang gửi yêu cầu tạo SFX...';
      const r = await fetch('/audio/sfx', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body)
      });
      const d = await r.json();
      if (!r.ok) {
        st.textContent = `Lỗi: ${d.detail || JSON.stringify(d)}`;
        return;
      }
      if (d.status === 'completed') {
        st.textContent = `Hoàn tất: ${d.asset_id} (${d.cache_hit ? 'Cache hit' : d.latency_ms + 'ms'})`;
        await refreshAll();
        return;
      }
      if (d.job_id) {
        st.textContent = `Đã xếp hàng job ${d.job_id}, đang render...`;
        pollJob(d.job_id);
      }
    }

    async function pollJob(jobId) {
      const st = document.getElementById('gen-status');
      for (let i = 0; i < 120; i++) {
        await new Promise(res => setTimeout(res, 1500));
        const r = await fetch(`/jobs/${jobId}`);
        if (!r.ok) break;
        const j = await r.json();
        if (j.status === 'completed') {
          st.textContent = `Hoàn tất job ${jobId} -> ${j.asset_id} (${j.latency_ms}ms)`;
          await refreshAll();
          return;
        }
        if (j.status === 'failed' || j.status === 'cancelled') {
          st.textContent = `Job thất bại: ${j.error_message || j.status}`;
          return;
        }
        st.textContent = `Job ${jobId}: ${j.status}...`;
      }
    }

    async function deleteAudio(id) {
      if (!confirm('Xóa file âm thanh này khỏi thư viện?')) return;
      await fetch(`/audio/${id}`, { method: 'DELETE' });
      await refreshAll();
    }

    async function unloadVram() {
      const r = await fetch('/system/unload', { method: 'POST' });
      const d = await r.json();
      document.getElementById('gen-status').textContent =
        d.unloaded_provider ? `Đã giải phóng VRAM từ ${d.unloaded_provider}` : 'VRAM đang trống.';
      await loadSystem();
    }

    function copyText(txt) {
      navigator.clipboard?.writeText(txt);
      document.getElementById('gen-status').textContent = `Đã copy: ${txt}`;
    }

    async function refreshAll() { await Promise.all([loadSystem(), loadAudioLibrary()]); }
    refreshAll();
  </script>
</body>
</html>
"""


def render_audio_webui() -> str:
    """Điền địa chỉ kho ảnh v1 (IMEJI_URL do Izumi cấp) vào trang."""
    v1 = (os.environ.get("IMEJI_URL") or "http://127.0.0.1:8001").rstrip("/")
    return AUDIO_WEBUI_HTML.replace("__IMEJI_URL__", v1)
