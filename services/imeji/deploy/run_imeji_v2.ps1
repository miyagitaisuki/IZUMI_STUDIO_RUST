# Foreground launcher for IMEJI v2 on Windows 10/11 (RX 6600 8GB)
$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$env:WEB_CONCURRENCY = "1"
$env:IMEJI_CONFIG = Join-Path $RepoRoot "config\imeji.yaml"

# Read host/port from config/imeji.yaml so launcher never drifts from settings
$BindInfo = python -c "from imeji.v2.config import load_settings; s = load_settings(); print(f'{s.server.host}|{s.server.port}')"
if ($LASTEXITCODE -ne 0 -or -not $BindInfo) {
    $BindHost = "127.0.0.1"
    $BindPort = "8002"
} else {
    $Parts = $BindInfo.Trim().Split("|")
    $BindHost = $Parts[0]
    $BindPort = $Parts[1]
}

Write-Host "Starting IMEJI v2 Headless Engine on http://${BindHost}:${BindPort} (workers=1)..." -ForegroundColor Cyan
python -m uvicorn imeji.v2.api.app:app --host $BindHost --port $BindPort --workers 1
