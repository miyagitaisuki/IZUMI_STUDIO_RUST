param(
    [switch]$IsPullRequest,
    [switch]$StrictCloneReason,
    [string]$BaseRef = "main"
)

$ErrorActionPreference = "Stop"
$errors = 0
$warnings = 0

$roots = @("crates", "apps/izumi-ui/src-tauri/src") | Where-Object { Test-Path $_ }
$srcFiles = foreach ($r in $roots) {
    Get-ChildItem -Path $r -Recurse -Filter "*.rs" | Where-Object {
        $_.FullName -match "[\\/]src[\\/]"
    }
}

foreach ($file in $srcFiles) {
    $lines = Get-Content -Path $file.FullName -Encoding UTF8
    $inTestModule = $false

    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        $lineNo = $i + 1

        if ($line -match "#\[cfg\(test\)\]") {
            $inTestModule = $true
        }
        if ($inTestModule) { continue }

        # Rule [10]: Every Rust unsafe keyword (not string literals) must have a nearby `// SAFETY:` comment
        $noStrings = [regex]::Replace($line, '"(?:\\.|[^"\\])*"', '""')
        if ($noStrings -match "(^|[\s(=;])unsafe\s*(fn|trait|impl|extern|\{)" -and $line -notmatch "^\s*//") {
            $prev1 = if ($i -ge 1) { $lines[$i - 1] } else { "" }
            $prev2 = if ($i -ge 2) { $lines[$i - 2] } else { "" }
            if ($line -notmatch "//\s*SAFETY:" -and $prev1 -notmatch "//\s*SAFETY:" -and $prev2 -notmatch "//\s*SAFETY:") {
                Write-Host "::error file=$($file.FullName),line=$lineNo::Rule [10] violation: 'unsafe' without '// SAFETY:' comment."
                $errors++
            }
        }

        # Rule [8]: Forbid std::thread::sleep inside production code
        if ($line -match "thread::sleep\s*\(" -and $line -notmatch "^\s*//") {
            Write-Host "::error file=$($file.FullName),line=$lineNo::Rule [8] violation: blocking thread::sleep() found in production code."
            $errors++
        }

        # Rule [4]: Every .clone() should document // CLONE_REASON:
        if ($line -match "\.clone\s*\(" -and $line -notmatch "^\s*//" -and $line -notmatch "CLONE_REASON:") {
            $prev1 = if ($i -ge 1) { $lines[$i - 1] } else { "" }
            if ($prev1 -notmatch "CLONE_REASON:") {
                if ($StrictCloneReason) {
                    Write-Host "::error file=$($file.FullName),line=$lineNo::Rule [4] violation: .clone() missing '// CLONE_REASON:'."
                    $errors++
                } else {
                    Write-Host "::warning file=$($file.FullName),line=$lineNo::Rule [4] reminder: .clone() missing '// CLONE_REASON:'."
                    $warnings++
                }
            }
        }
    }
}

# Mandatory Repo Rule: PRs touching main must update README.md changelog
if ($IsPullRequest) {
    $changed = git diff --name-only "origin/$BaseRef...HEAD" 2>$null
    if ($LASTEXITCODE -eq 0 -and ($changed -notcontains "README.md")) {
        Write-Host "::error::Mandatory repo rule violation: README.md ('Lịch sử thay đổi') must be updated before merging PR."
        $errors++
    }
}

Write-Host "Guardrails summary: $errors error(s), $warnings warning(s)."
if ($errors -gt 0) {
    exit 1
}
