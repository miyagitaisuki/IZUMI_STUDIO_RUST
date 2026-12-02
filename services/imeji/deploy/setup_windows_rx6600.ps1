# Setup helper for IMEJI v2 on Windows 10/11 + AMD Radeon RX 6600 8GB
param(
    [switch]$CreateAudioVenv = $false,
    [switch]$InstallServerExtras = $false,
    [string]$AudioPythonExe = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

Write-Host "=== IMEJI v2 Windows RX 6600 Setup ===" -ForegroundColor Cyan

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

# 2. Check Vulkan sd-server.exe / sd-cli.exe
$SdServer = Join-Path $RepoRoot "tools\sd_cpp\sd-server.exe"
$SdCli = Join-Path $RepoRoot "tools\sd_cpp\sd-cli.exe"
if ((Test-Path $SdServer) -or (Test-Path $SdCli)) {
    Write-Host "[OK] Found stable-diffusion.cpp binary in tools\sd_cpp\" -ForegroundColor Green
} else {
    Write-Host "[ACTION NEEDED] Download Windows Vulkan release (bin-win-vulkan-x64.zip) from:" -ForegroundColor Yellow
    Write-Host "  https://github.com/leejet/stable-diffusion.cpp/releases" -ForegroundColor Yellow
    Write-Host "  Extract sd-server.exe & sd-cli.exe into: $RepoRoot\tools\sd_cpp\" -ForegroundColor Yellow
}

# 2b. Check Vulkan ace-server.exe (acestep.cpp for 48kHz stereo music - 0 PyTorch/DirectML required!)
$AceServer = Join-Path $RepoRoot "tools\acestep_cpp\ace-server.exe"
if (Test-Path $AceServer) {
    Write-Host "[OK] Found acestep.cpp Vulkan binary in tools\acestep_cpp\ace-server.exe" -ForegroundColor Green
} else {
    Write-Host "[ACTION NEEDED] Download acestep.cpp Windows Vulkan binaries into: $RepoRoot\tools\acestep_cpp\" -ForegroundColor Yellow
    Write-Host "  Prebuilt Win64: https://www.serveurperso.com/temp/acestep.cpp-win64/build/Release/" -ForegroundColor Yellow
    Write-Host "  GGUF Models:    https://huggingface.co/Serveurperso/ACE-Step-1.5-GGUF -> $RepoRoot\models\acestep\" -ForegroundColor Yellow
}

# 3. Check ffmpeg
if (Get-Command ffmpeg -ErrorAction SilentlyContinue) {
    Write-Host "[OK] ffmpeg found on PATH (used for ITU-R BS.1770 -14 LUFS & OGG fallback)." -ForegroundColor Green
} else {
    Write-Host "[WARN] ffmpeg not found. Install via: winget install Gyan.FFmpeg" -ForegroundColor Yellow
}

# 4. Optional main-server audio DSP extras (soundfile + pyloudnorm)
if ($InstallServerExtras) {
    Write-Host "Installing soundfile + pyloudnorm into main server Python..." -ForegroundColor Cyan
    python -m pip install soundfile scipy pyloudnorm
    if ($LASTEXITCODE -ne 0) { throw "Failed installing main server audio extras." }
}

# 5. Optional isolated .venv-audio with Python 3.10-3.12 (required by torch-directml)
if ($CreateAudioVenv) {
    $SelectedPy = $AudioPythonExe
    if (-not $SelectedPy) {
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        try {
            foreach ($ver in @("-3.12", "-3.11", "-3.10")) {
                $probe = & py $ver -c "import sys; print(sys.executable)" 2>$null
                if ($LASTEXITCODE -eq 0 -and $probe) {
                    $SelectedPy = ($probe | Select-Object -First 1).ToString().Trim()
                    break
                }
            }
        } finally {
            $ErrorActionPreference = $prevEap
        }
    }
    if (-not $SelectedPy) {
        throw "torch-directml requires Python 3.10, 3.11, or 3.12 (default Python 3.15 is unsupported). Pass -AudioPythonExe <path>."
    }
    Write-Host "[OK] Using compatible Audio Python: $SelectedPy" -ForegroundColor Green

    $VenvDir = Join-Path $RepoRoot ".venv-audio"
    if (-not (Test-Path $VenvDir)) {
        Write-Host "Creating isolated audio venv at $VenvDir ..." -ForegroundColor Cyan
        & $SelectedPy -m venv $VenvDir
        if ($LASTEXITCODE -ne 0) { throw "Failed to create .venv-audio." }
    }
    $PyExe = Join-Path $VenvDir "Scripts\python.exe"
    & $PyExe -m pip install --upgrade pip
    if ($LASTEXITCODE -ne 0) { throw "Failed upgrading pip in .venv-audio." }

    # Pin transformers/diffusers/accelerate compatible with torch==2.4.1 (required by torch-directml)
    & $PyExe -m pip install "torch-directml" "transformers>=4.44.0,<4.49.0" "diffusers>=0.30.0,<0.33.0" "accelerate>=0.34.0,<1.4.0" "huggingface-hub>=0.25.0,<1.0" soundfile scipy "numpy<2.3" pyloudnorm
    if ($LASTEXITCODE -ne 0) { throw "Failed installing torch-directml & audio packages." }

    & $PyExe -c "import torch_directml; print('DirectML GPU:', torch_directml.device_name(0))"
    if ($LASTEXITCODE -ne 0) { Write-Host "[WARN] DirectML probe failed; worker will fall back to CPU." -ForegroundColor Yellow }
} else {
    Write-Host "[INFO] Pass -CreateAudioVenv to install .venv-audio (Python 3.10-3.12 + torch-directml)." -ForegroundColor Gray
}
