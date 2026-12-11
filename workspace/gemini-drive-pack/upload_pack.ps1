# Tải bổ sung (hoặc cập nhật với -Update) các file lên Drive, có nghỉ để tránh giới hạn tốc độ.
param([switch]$Update)
# gdrive thường không nằm trong PATH: dùng bản của plugin Gemini (giống drive_handoff.py) nếu thiếu.
if (-not (Get-Command gdrive -ErrorAction SilentlyContinue)) {
    $gdriveDir = Join-Path $HOME '.gemini\config\plugins\gdrive\skills\gdrive\scripts'
    if (Test-Path (Join-Path $gdriveDir 'gdrive.cmd')) { $env:Path += ";$gdriveDir" }
}
$pack = $PSScriptRoot
$rootId = '1l24TWC0q-xIQ7bRejEO3pDaBRs7HsVHk'
function FlatFiles($o) {
    # Chuẩn hóa kết quả DriveLs thành danh sách file phẳng: API hiccup có thể
    # trả rỗng/lồng mảng, đem nguyên đi update sẽ fail hàng loạt (chốt 2026-12-11).
    if ($null -eq $o) { return }
    if ($o -is [array]) { foreach ($x in $o) { FlatFiles $x } }
    elseif ($null -ne $o.name -and $null -ne $o.id) { $o }
}
function DriveMap($id) {
    $h = @{}
    $items = @(FlatFiles (DriveLs $id))
    if ($items.Count -eq 0) {
        # Thư mục Drive mới thật sự rỗng (upload lần đầu) cũng liệt kê rỗng:
        # chờ rồi đọc lại một lần; vẫn rỗng thì coi là rỗng thật và ghi nhận
        # (hiccup thoáng qua khó lặp 2 lần liên tiếp). Chốt 2026-12-11.
        Start-Sleep 5
        $items = @(FlatFiles (DriveLs $id))
        if ($items.Count -eq 0) { Write-Output "WARN: Drive trả rỗng cho $id, coi là thư mục trống" }
    }
    $items | ForEach-Object { $h[$_.name] = $_.id }
    return $h
}
function DriveLs($id) {
    # Liệt kê có retry: API Drive thỉnh thoảng lỗi thoáng qua, mà lỗi ở đây
    # sẽ tạo trùng file/thư mục nên phải chắc chắn (chốt 2026-12-11).
    for ($i=0; $i -lt 4; $i++) {
        $json = gdrive readonly ls $id --max 200 --json 2>$null | Out-String
        if ($LASTEXITCODE -eq 0) { return $json | ConvertFrom-Json }
        Start-Sleep 10
    }
    # Liệt kê lỗi mà coi như rỗng thì sẽ tạo trùng file và thư mục: dừng hẳn.
    throw "không liệt kê được thư mục Drive $id"
}
$fail = 0
function Sync($localDir, $driveId) {
    $map = DriveMap $driveId
    foreach ($f in Get-ChildItem $localDir -File | Where-Object { $_.Name -notin 'build_pack.ps1','upload_pack.ps1' }) {
        $fid = $map[$f.Name]
        if ($fid -and -not $Update) { continue }
        for ($i=0; $i -lt 4; $i++) {
            if ($fid) {
                $o = gdrive mutate update $fid $f.FullName 2>&1 | Out-String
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
        $map = DriveMap $driveId
        $rid = $map[$d.Name]
        if (-not $rid) {
            gdrive mutate mkdir $d.Name --parent $driveId 2>&1 | Out-Null
            Start-Sleep 5
            $map = DriveMap $driveId
            $rid = $map[$d.Name]
        }
        if ($rid) { Sync $d.FullName $rid } else { "FAIL mkdir $($d.FullName)"; $script:fail++ }
    }
}
Sync $pack $rootId
"fail=$fail"


