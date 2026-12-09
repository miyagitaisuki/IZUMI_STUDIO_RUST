@echo off
rem Double-click: mo Rust Izumi Hub (port 8700), bat dich vu va mo dashboard.
setlocal
if exist "%~dp0target\release\izumi.exe" (
    "%~dp0target\release\izumi.exe" hub dashboard --up --open
    goto :done
)
where izumi >nul 2>&1
if %errorlevel%==0 (
    izumi hub dashboard --up --open
    goto :done
)
cargo run --release -p izumi-cli -- hub dashboard --up --open
:done
pause
