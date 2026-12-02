@echo off
rem Double-click: start every Izumi service and open the dashboard.
call "%~dp0izumi.cmd" serve --up --open
pause
