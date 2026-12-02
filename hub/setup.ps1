# Dựng xưởng video izumi-studio trên máy Windows mới (gộp từ setup.ps1 của hub cũ LINE_OPEN\hub).
#   powershell -ExecutionPolicy Bypass -File hub\setup.ps1            # clone repo còn riêng + tạo junction + kiểm tra
#   powershell -ExecutionPolicy Bypass -File hub\setup.ps1 -Tools     # cài công cụ hệ thống qua winget trước
#   powershell -ExecutionPolicy Bypass -File hub\setup.ps1 -Deps      # cài thư viện từng phần (pip/bun/npm)
#   powershell -ExecutionPolicy Bypass -File hub\setup.ps1 -All       # tạo cả junction tùy chọn
param([switch]$Tools, [switch]$Deps, [switch]$All)
$ErrorActionPreference = 'Stop'
$hub = $PSScriptRoot

if ($Tools) {
    # winget hỏi xác nhận nguồn ở lần chạy đầu. Mở lại PowerShell sau khi cài để PATH cập nhật.
    $pkgs = 'Git.Git', 'Python.Python.3.13', 'OpenJS.NodeJS.LTS', 'Gyan.FFmpeg', 'moonrepo.proto'
    foreach ($p in $pkgs) { winget install --id $p -e --accept-package-agreements }
    Write-Host 'Sau khi cài proto: chạy "proto install bun" trong apps\opencut.'
}

$py = Get-Command python -ErrorAction SilentlyContinue
if (-not $py) { throw 'Chưa có Python >= 3.10. Chạy lại với -Tools hoặc cài từ python.org.' }
& python -c "import sys; sys.exit(0 if sys.version_info >= (3, 10) else 1)"
if ($LASTEXITCODE -ne 0) { throw 'Izumi cần Python >= 3.10.' }

$izumiArgs = @('setup')
if ($Deps) { $izumiArgs += '--deps' }
if ($All) { $izumiArgs += '--all' }
& "$hub\izumi.cmd" @izumiArgs
& "$hub\izumi.cmd" doctor --quick

Write-Host ''
Write-Host 'Việc còn lại (không tự động được):'
Write-Host '  1. Chép dữ liệu ngoài git: xem "hub\izumi.cmd data". Từ các repo cũ trên cùng máy:'
Write-Host '     hub\izumi.cmd data seed --from D:\AI'
Write-Host '  2. Tạo services\imeji\.env và điền GEMINI_API_KEY.'
Write-Host '  3. Cài AivisSpeech qua app textts-gui (hoặc chép %APPDATA%\textts-gui\aivis).'
Write-Host '  4. Chạy "hub\izumi.cmd link" để tạo nốt các junction có đích vừa chép.'
Write-Host '  5. Bấm đúp hub\start-izumi.cmd  →  http://127.0.0.1:8700'
