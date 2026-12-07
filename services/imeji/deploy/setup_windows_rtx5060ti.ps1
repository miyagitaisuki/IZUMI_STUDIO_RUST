# Setup helper for IMEJI v2 on Windows 10/11 + NVIDIA GeForce RTX 5060 Ti 16GB (CUDA)
param(
    [switch]$CreateAudioVenv = $false,
    [switch]$InstallServerExtras = $false,
    [string]$AudioPythonExe = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

Write-Host "=== IMEJI v2 Windows RTX 5060 Ti 16GB (CUDA) Setup ===" -ForegroundColor Cyan

# 1. Create required local directories (never touches v1 assets/characters or imeji.db)
$Dirs = @(
    "tools\sd_cpp",
    "tools\acestep_cpp",
    "models\image",
    "models\loras",
    "models\acestep",
    "models\acestep_adapters",
    "models\audio",
    "plugins",
    "assets\images",
    "assets\audio",
    "assets\cache",
    "assets\metadata\items",
    "assets\thumbnails"
)
foreach ($d in $Dirs) {
    $full = Join-Path $RepoRoot $d
    New-Item -ItemType Directory -Force -Path $full | Out-Null
}
Write-Host "[OK] Directory layout ready." -ForegroundColor Green

# 2. Check CUDA/Vulkan sd-server.exe / sd-cli.exe
$SdServer = Join-Path $RepoRoot "tools\sd_cpp\sd-server.exe"
$SdCli = Join-Path $RepoRoot "tools\sd_cpp\sd-cli.exe"
if ((Test-Path $SdServer) -or (Test-Path $SdCli)) {
    Write-Host "[OK] Found stable-diffusion.cpp binary in tools\sd_cpp\" -ForegroundColor Green
} else {
    Write-Host "[ACTION NEEDED] Download Windows CUDA release (bin-win-cuda12-x64.zip or vulkan) from:" -ForegroundColor Yellow
    Write-Host "  https://github.com/leejet/stable-diffusion.cpp/releases" -ForegroundColor Yellow
    Write-Host "  Extract sd-server.exe & sd-cli.exe into: $RepoRoot\tools\sd_cpp\" -ForegroundColor Yellow
}

# 2b. Check ace-server.exe (acestep.cpp)
$AceServer = Join-Path $RepoRoot "tools\acestep_cpp\ace-server.exe"
if (Test-Path $AceServer) {
    Write-Host "[OK] Found acestep.cpp binary in tools\acestep_cpp\ace-server.exe" -ForegroundColor Green
} else {
    Write-Host "[ACTION NEEDED] Download acestep.cpp Windows binaries into: $RepoRoot\tools\acestep_cpp\" -ForegroundColor Yellow
    Write-Host "  GGUF Models -> $RepoRoot\models\acestep\" -ForegroundColor Yellow
}

# 3. Check ffmpeg + NVENC
if (Get-Command ffmpeg -ErrorAction SilentlyContinue) {
    Write-Host "[OK] ffmpeg found on PATH." -ForegroundColor Green
} else {
    Write-Host "[WARN] ffmpeg not found. Install via: winget install Gyan.FFmpeg" -ForegroundColor Yellow
}

# 4. Sync main IMEJI .venv with uv (Python 3.12)
if (Get-Command uv -ErrorAction SilentlyContinue) {
    Write-Host "Syncing services/imeji/.venv via uv..." -ForegroundColor Cyan
    & uv sync --python 3.12 --extra dev --extra postprocess
    if ($LASTEXITCODE -ne 0) { throw "Failed uv sync in services/imeji." }
} elseif ($InstallServerExtras) {
    python -m pip install soundfile scipy pyloudnorm
    if ($LASTEXITCODE -ne 0) { throw "Failed installing main server audio extras." }
}

# 5. Optional isolated .venv-audio with Python 3.12 + PyTorch CUDA (Blackwell sm_120: cu128+)
if ($CreateAudioVenv) {
    $VenvDir = Join-Path $RepoRoot ".venv-audio"
    if (Get-Command uv -ErrorAction SilentlyContinue) {
        if (-not (Test-Path $VenvDir)) {
            Write-Host "Creating isolated audio venv at $VenvDir (Python 3.12)..." -ForegroundColor Cyan
            & uv venv $VenvDir --python 3.12
            if ($LASTEXITCODE -ne 0) { throw "Failed to create .venv-audio with uv." }
        }
        $PyExe = Join-Path $VenvDir "Scripts\python.exe"
        & uv pip install --python $PyExe --index-url https://download.pytorch.org/whl/cu128 torch torchaudio
        if ($LASTEXITCODE -ne 0) { throw "Failed installing PyTorch cu128 in .venv-audio." }
        # Pin transformers==4.48.3 & diffusers==0.32.2: AudioLDM2Pipeline uses GPT2Model._update_model_kwargs_for_generation (removed in transformers>=4.49)
        & uv pip install --python $PyExe "transformers==4.48.3" "diffusers==0.32.2" "accelerate>=0.34.0" "huggingface-hub>=0.25.0,<1.0" soundfile scipy "numpy<2.3" pyloudnorm
        if ($LASTEXITCODE -ne 0) { throw "Failed installing audio worker packages in .venv-audio." }
    } else {
        throw "uv is required to create .venv-audio cleanly on Python 3.12."
    }

    & $PyExe -c "import torch; print('CUDA:', torch.cuda.is_available(), torch.cuda.get_device_name(0) if torch.cuda.is_available() else 'none')"
    if ($LASTEXITCODE -ne 0) { Write-Host "[WARN] CUDA probe failed." -ForegroundColor Yellow }
} else {
    Write-Host "[INFO] Pass -CreateAudioVenv to install .venv-audio (Python 3.12 + PyTorch CUDA cu128)." -ForegroundColor Gray
}
