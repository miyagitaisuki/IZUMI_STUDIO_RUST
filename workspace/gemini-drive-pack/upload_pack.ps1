# Tải bổ sung (hoặc cập nhật với -Update) các file lên Drive, có nghỉ để tránh giới hạn tốc độ.
param([switch]$Update)
# gdrive thường không nằm trong PATH: dùng bản của plugin Gemini (giống drive_handoff.py) nếu thiếu.
if (-not (Get-Command gdrive -ErrorAction SilentlyContinue)) {
    $gdriveDir = Join-Path $HOME '.gemini\config\plugins\gdrive\skills\gdrive\scripts'
    if (Test-Path (Join-Path $gdriveDir 'gdrive.cmd')) { $env:Path += ";$gdriveDir" }
}
$pack = $PSScriptRoot
$rootId = '1l24TWC0q-xIQ7bRejEO3pDaBRs7HsVHk'
function DriveLs($id) {
    $json = gdrive readonly ls $id --max 200 --json 2>$null | Out-String
    # Liệt kê lỗi mà coi như rỗng thì sẽ tạo trùng file và thư mục: dừng hẳn.
    if ($LASTEXITCODE -ne 0) { throw "không liệt kê được thư mục Drive $id" }
    $json | ConvertFrom-Json
}
$fail = 0
function Sync($localDir, $driveId) {
    $remote = @(DriveLs $driveId)
    foreach ($f in Get-ChildItem $localDir -File | Where-Object { $_.Name -notin 'build_pack.ps1','upload_pack.ps1','drive_handoff.py','pack_check.py' }) {
        $existing = $remote | Where-Object { $_.name -eq $f.Name } | Select-Object -First 1
        if ($existing -and -not $Update) { continue }
        for ($i=0; $i -lt 4; $i++) {
            if ($existing) {
                $o = gdrive mutate update $existing.id $f.FullName 2>&1 | Out-String
            } else {
                $o = gdrive mutate upload $f.FullName --parent $driveId 2>&1 | Out-String
            }
            if ($LASTEXITCODE -eq 0) { "ok $($f.FullName)"; break }
            Start-Sleep 20
        }
        if ($LASTEXITCODE -ne 0) { "FAIL $($f.FullName)"; $script:fail++ }
        Start-Sleep 2
    }
    foreach ($d in Get-ChildItem $localDir -Directory | Where-Object { $_.Name -ne '__pycache__' }) {
        $r = $remote | Where-Object { $_.name -eq $d.Name } | Select-Object -First 1
        if (-not $r) {
            gdrive mutate mkdir $d.Name --parent $driveId 2>&1 | Out-Null
            $r = @(DriveLs $driveId) | Where-Object { $_.name -eq $d.Name } | Select-Object -First 1
        }
        if ($r) { Sync $d.FullName $r.id } else { "FAIL mkdir $($d.FullName)"; $script:fail++ }
    }
}
Sync $pack $rootId
"fail=$fail"


