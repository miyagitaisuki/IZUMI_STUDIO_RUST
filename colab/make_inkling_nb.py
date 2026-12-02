import json, os

def md(s): return {'cell_type': 'markdown', 'metadata': {}, 'source': s.splitlines(True)}
def code(s): return {'cell_type': 'code', 'metadata': {}, 'execution_count': None, 'outputs': [], 'source': s.splitlines(True)}

cells = [
    md('# Inkling 2 Mini (llama.cpp) trên Colab L4 High-RAM\nRuntime > Change runtime type > L4 GPU + High-RAM.'),
    code('!nvidia-smi --query-gpu=name,memory.total --format=csv\n!free -g | head -2\n!df -h /content | tail -1'),
    md('## 1. Build llama.cpp (L4 = sm_89; đổi 75 nếu chạy T4)'),
    code('!git clone --depth 1 https://github.com/ggml-org/llama.cpp\n'
         '!cmake llama.cpp -B llama.cpp/build -DGGML_CUDA=ON -DCMAKE_CUDA_ARCHITECTURES=89 -DLLAMA_CURL=OFF\n'
         '!cmake --build llama.cpp/build -j --target llama-server llama-cli'),
    md('## 2. Tải model (Q4_K_XL 17.6 GB + mmproj). T4: đổi sang UD-IQ3_XXS'),
    code('QUANT = "Inkling-2-Mini-UD-Q4_K_XL.gguf"\n'
         '!pip -q install huggingface_hub hf_transfer\n'
         '!HF_HUB_ENABLE_HF_TRANSFER=1 hf download unsloth/Inkling-2-Mini-GGUF {QUANT} mmproj-F16.gguf --local-dir /content/m'),
    md('## 3. Chọn chế độ\n- `balanced`: KV trên GPU, nén q8_0, ctx 128K\n- `max_ctx`: KV lên RAM (`-nkvo`), ctx 512K. Giảm CTX nếu hết RAM.'),
    code('import secrets; KEY = secrets.token_urlsafe(24)\n'
         'MODE = "balanced"   # "balanced" | "max_ctx"\n'
         'CTX = 131072 if MODE == "balanced" else 524288\n'
         'extra = "-fa on" if MODE == "balanced" else "-nkvo"\n'
         'cmd = (f"nohup llama.cpp/build/bin/llama-server -m /content/m/{QUANT} --mmproj /content/m/mmproj-F16.gguf "\n'
         '       f"-ngl 99 -c {CTX} {extra} -ctk q8_0 -ctv q8_0 --jinja --api-key {KEY} --host 127.0.0.1 --port 8080 > /content/server.log 2>&1 &")\n'
         'import subprocess; subprocess.Popen(cmd, shell=True); print(cmd)'),
    code('import time, urllib.request\n'
         'for _ in range(120):\n'
         '    try:\n'
         '        urllib.request.urlopen("http://127.0.0.1:8080/health"); print("READY"); break\n'
         '    except Exception: time.sleep(5)\n'
         '!grep -iE "KV buffer|model buffer|error|unknown arch" /content/server.log | head\n'
         '!nvidia-smi --query-gpu=memory.used,memory.total --format=csv\n'
         '!free -g | head -2'),
    md('## 3b. Tunnel Cloudflare -> lấy URL + KEY để dán cho Antigravity'),
    code('!wget -q https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64 -O cloudflared && chmod +x cloudflared\n'
         'import subprocess, re, time\n'
         'subprocess.Popen("nohup ./cloudflared tunnel --url http://127.0.0.1:8080 > /content/tunnel.log 2>&1 &", shell=True)\n'
         'url = None\n'
         'for _ in range(30):\n'
         '    time.sleep(2)\n'
         '    m = re.search(r"https://[a-z0-9-]+\\.trycloudflare\\.com", open("/content/tunnel.log").read())\n'
         '    if m: url = m.group(0); break\n'
         'print("URL:", url)\n'
         'from google.colab import drive; drive.mount("/content/drive")\n'
         'import os, json; os.makedirs("/content/drive/MyDrive/inkling", exist_ok=True)\n'
         'json.dump({"url": url, "api_key": KEY, "ts": time.time()}, open("/content/drive/MyDrive/inkling/endpoint.json", "w"))\n'
         'drive.flush_and_unmount(); print("Đã ghi endpoint.json vào Drive/inkling")'),
    md('## 4. Thử'),
    code('import json, urllib.request, time\n'
         'req = urllib.request.Request("http://127.0.0.1:8080/v1/chat/completions",\n'
         '  data=json.dumps({"messages":[{"role":"user","content":"Xin chào, giới thiệu ngắn về bạn."}],"max_tokens":200}).encode(),\n'
         '  headers={"Content-Type":"application/json","Authorization":"Bearer "+KEY})\n'
         't=time.time(); r=json.load(urllib.request.urlopen(req))\n'
         'print(r["choices"][0]["message"]["content"]); print(r.get("timings"), round(time.time()-t,1), "s")'),
]
nb = {'cells': cells,
      'metadata': {'accelerator': 'GPU', 'kernelspec': {'name': 'python3', 'display_name': 'Python 3'}},
      'nbformat': 4, 'nbformat_minor': 5}
out = os.path.join(os.path.dirname(__file__), 'inkling2_mini_l4.ipynb')
json.dump(nb, open(out, 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
print('ok', out)
