#Requires -Version 5.1
[CmdletBinding()]
param(
    [switch]$SkipDoc,
    [switch]$StrictUnwrap
)

$ErrorActionPreference = "Stop"

function Write-Step([string]$Title) {
    Write-Host ""
    Write-Host $Title -ForegroundColor Cyan
}

function Invoke-Cargo([string[]]$CargoArgs) {
    & cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed (exit $LASTEXITCODE): cargo $($CargoArgs -join ' ')"
    }
}

Write-Host "==============================" -ForegroundColor Green
Write-Host " IZUMI_STUDIO_RUST Review" -ForegroundColor Green
Write-Host "==============================" -ForegroundColor Green

Write-Step "[1/6] Formatting check (cargo fmt --all --check)..."
Invoke-Cargo @("fmt", "--all", "--check")

Write-Step "[2/6] Clippy lint (workspace --all-targets -D warnings)..."
Invoke-Cargo @("clippy", "--workspace", "--all-targets", "--", "-D", "warnings")

Write-Step "[3/6] Workspace tests & doctests..."
Invoke-Cargo @("test", "--workspace")
Invoke-Cargo @("test", "--workspace", "--doc")

if (-not $SkipDoc) {
    Write-Step "[4/6] Documentation build (cargo doc --workspace --no-deps)..."
    $prevRustdocFlags = $env:RUSTDOCFLAGS
    try {
        $env:RUSTDOCFLAGS = "-D warnings"
        Invoke-Cargo @("doc", "--workspace", "--no-deps")
    }
    finally {
        $env:RUSTDOCFLAGS = $prevRustdocFlags
    }
}
else {
    Write-Step "[4/6] Documentation build skipped (-SkipDoc)."
}

Write-Step "[5/6] Security & unused dependency tools (optional)..."
if (Get-Command cargo-audit -ErrorAction SilentlyContinue) {
    & cargo audit
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "cargo audit reported advisories (exit $LASTEXITCODE)"
    }
}
else {
    Write-Host "[SKIP] cargo-audit not installed (install: cargo install --locked cargo-audit)" -ForegroundColor Yellow
}

if (Get-Command cargo-machete -ErrorAction SilentlyContinue) {
    & cargo machete
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "cargo-machete reported unused dependencies (exit $LASTEXITCODE)"
    }
}
else {
    Write-Host "[SKIP] cargo-machete not installed (install: cargo install --locked cargo-machete)" -ForegroundColor Yellow
}

Write-Step "[6/6] AI Code Smell Scan (production code vs #[cfg(test)])..."
$roots = @("crates", "apps/izumi-ui/src-tauri/src") | Where-Object { Test-Path $_ }
$rsFiles = foreach ($root in $roots) {
    Get-ChildItem -Path $root -Recurse -Filter "*.rs" | Where-Object {
        $_.FullName -notmatch "\\target\\" -and $_.FullName -notmatch "\\tests\\"
    }
}

$counts = [ordered]@{
    "unwrap()"     = 0
    "expect("      = 0
    "unsafe"       = 0
    "Arc<Mutex"    = 0
    "tokio::spawn" = 0
    ".clone()"     = 0
}
$unwrapHits = @()

foreach ($file in $rsFiles) {
    $lines = Get-Content -Path $file.FullName -Encoding UTF8
    $inTestMod = $false
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        if (-not $inTestMod -and $line -match '^\s*#\[cfg\(test\)\]') {
            $inTestMod = $true
        }
        if ($inTestMod) {
            continue
        }
        if ($line -match '\.unwrap\(') {
            $counts["unwrap()"]++
            $unwrapHits += "$($file.FullName):$($i + 1): $($line.Trim())"
        }
        if ($line -match '\.expect\(') { $counts["expect("]++ }
        if ($line -match '\bunsafe\b') { $counts["unsafe"]++ }
        if ($line -match 'Arc<\s*(?:tokio::sync::|std::sync::)?Mutex') { $counts["Arc<Mutex"]++ }
        if ($line -match 'tokio::spawn') { $counts["tokio::spawn"]++ }
        if ($line -match '\.clone\(\)') { $counts[".clone()"]++ }
    }
}

foreach ($kv in $counts.GetEnumerator()) {
    Write-Host ("  {0,-14}: {1}" -f $kv.Key, $kv.Value)
}

if ($unwrapHits.Count -gt 0) {
    Write-Host ""
    Write-Warning "Found $($unwrapHits.Count) .unwrap() call(s) in non-test code:"
    $unwrapHits | ForEach-Object { Write-Host "  $_" -ForegroundColor Yellow }
    if ($StrictUnwrap) {
        throw "StrictUnwrap enabled and non-test .unwrap() calls were found."
    }
}

Write-Host ""
Write-Host "Review completed." -ForegroundColor Green
