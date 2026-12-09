# Gom file nhẹ từ repo vào gói Drive cho Nagi (Gemini App). Chạy lại bất cứ lúc nào để làm mới.
# -Upload: sau khi sinh xong mới gọi upload_pack.ps1 -Update (lỗi thì dừng, không đẩy Drive).
param([switch]$Upload)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$oc   = "$root\apps\opencut"
$pack = $PSScriptRoot

function CopyTo($src, $dstDir) {
    if (-not (Test-Path $src)) { Write-Warning "thiếu: $src"; return }
    New-Item -ItemType Directory -Force $dstDir | Out-Null
    Copy-Item $src $dstDir -Force
}

# assets.md sinh mới mỗi lần chạy bằng `izumi vislib assets` (thuần Rust).
function Write-AssetsMd($dst) {
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    $izumi = Join-Path $root 'target\release\izumi.exe'
    if (-not (Test-Path $izumi)) { $izumi = 'izumi' }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $izumi
    $psi.Arguments = 'vislib assets'
    $psi.WorkingDirectory = $root
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $utf8
    $psi.StandardErrorEncoding = $utf8
    try { $p = [System.Diagnostics.Process]::Start($psi) }
    catch { throw "không chạy được izumi (cần izumi.exe trong target\release hoặc PATH): $($_.Exception.Message)" }
    $outTask = $p.StandardOutput.ReadToEndAsync()
    $err = $p.StandardError.ReadToEnd()
    $p.WaitForExit()
    $out = $outTask.Result
    if ($p.ExitCode -ne 0) { throw "izumi vislib assets lỗi (mã $($p.ExitCode)), giữ nguyên $dst`n$err" }
    $text = ($out -replace "`r`n", "`n").TrimEnd()
    if (-not $text) { throw "izumi vislib assets ra rỗng, giữ nguyên $dst`n$err" }
    New-Item -ItemType Directory -Force (Split-Path -Parent $dst) | Out-Null
    [System.IO.File]::WriteAllText($dst, "$text`n", $utf8)
}

# 01_QUY-TAC
$q = "$pack\01_QUY-TAC"
CopyTo "$oc\.agent\rules\video-pipeline.md" $q
CopyTo "$oc\.agent\rules\remotion-coder.md" $q
CopyTo "$oc\DESIGN.md" $q
CopyTo "$root\docs\KICH-BAN-Y-TUONG-VIDEO.md" "$pack\02_MAU-DIRECTOR\_CHI-DIRECTOR"
CopyTo "$oc\scripts\vislib\CATALOG.md" $q
CopyTo "$root\docs\VISUALS-TOML-MAU.md" $q
CopyTo "$root\docs\IZUMI_QUALITY_ENGINE_DESIGN.md" $q
Write-AssetsMd "$q\assets.md"
CopyTo "$oc\pipeline\templates\y-tuong.md" "$q\mau"
CopyTo "$oc\pipeline\templates\doi-chieu.md" "$q\mau"
$sk = "$oc\.claude\skills\soan-bai-video"
CopyTo "$sk\SKILL.md" "$q\soan-bai-video"
CopyTo "$sk\references\*.md" "$q\soan-bai-video"

# Bài mẫu: khoá -> bài (thuần visuals.toml, không chép make_visuals.py)
$samples = [ordered]@{
    'TRY-N2'     = 'try-n2-48-52'
    'MINNA'      = 'minna-20'
    'THUONG-MAI' = 'biz-mail-ch4-2'
}
foreach ($k in $samples.Keys) {
    $l = $samples[$k]; $d = "$oc\lessons\$l"
    $dir  = "$pack\02_MAU-DIRECTOR\$k-$l"
    $cdir = "$pack\03_MAU-CODER\$k-$l"
    foreach ($f in 'y-tuong.md','doi-chieu.md','project.yaml','storyboard.json',"$l.script.vi.txt","$l.description.txt",'build\brief.md') {
        if (Test-Path "$d\$f") { CopyTo "$d\$f" $dir }
    }
    foreach ($f in 'project.yaml','storyboard.json',"$l.script.vi.txt",'visuals.toml','build\filtered_api_docs.md') {
        if (Test-Path "$d\$f") { CopyTo "$d\$f" $cdir }
    }
}

CopyTo "$root\tests\golden_lessons\fixtures\visuals_toml\biz-mail-ch4-2\visuals.toml" "$pack\03_MAU-CODER\THUONG-MAI-biz-mail-ch4-2"

foreach ($k in 'TRY-N2','MINNA','THUONG-MAI') {
    New-Item -ItemType Directory -Force "$pack\04_NGUON-GIAO-TRINH\$k" | Out-Null
    $n = "$pack\04_NGUON-GIAO-TRINH\$k\_THA-FILE-VAO-DAY.txt"
    if (-not (Test-Path $n)) { Set-Content $n "Thả PDF/ảnh giáo trình, ghi chú bài học khoá $k vào đây (chỉ file nhẹ)." -Encoding UTF8 }
}
New-Item -ItemType Directory -Force "$pack\05_BAI-MOI" | Out-Null
$n = "$pack\05_BAI-MOI\_MOI-BAI-MOT-THU-MUC.txt"
if (-not (Test-Path $n)) { Set-Content $n "Mỗi bài mới: thư mục <ten-bai>/ chứa y-tuong.md, storyboard.json, <ten>.script.vi.txt, visuals.toml, doi-chieu.md. Lỗi gate dán vào loi-gate.md." -Encoding UTF8 }

Get-ChildItem $pack -Recurse -File | Measure-Object Length -Sum | ForEach-Object { "{0} file, {1:N0} KB" -f $_.Count, ($_.Sum/1KB) }

if ($Upload) {
    $up = & "$pack\upload_pack.ps1" -Update 2>&1 | Out-String
    $up
    if ($up -notmatch 'fail=0') { throw "upload_pack.ps1 có lỗi: xem log ở trên" }
}
