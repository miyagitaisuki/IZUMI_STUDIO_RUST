@echo off
rem Izumi on Windows: izumi.cmd status, izumi.cmd up, izumi.cmd serve --open ...
setlocal
set "PYTHONPATH=%~dp0;%PYTHONPATH%"
if defined IZUMI_PYTHON (set "PY=%IZUMI_PYTHON%") else (set "PY=python")
"%PY%" -m izumi %*
