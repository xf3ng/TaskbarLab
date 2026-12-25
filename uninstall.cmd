@echo off
rem Stops TaskbarLab, gives the taskbar its shape back and removes what install.cmd and the settings added.
setlocal
set "AT=%USERPROFILE%\TaskbarLab"
cd /d "%USERPROFILE%"
if exist "%AT%\taskbar-lab.exe" (
  start "" /wait "%AT%\taskbar-lab.exe" stop
  ping -n 3 127.0.0.1 >nul
  start "" /wait "%AT%\taskbar-lab.exe" restore
)
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v TaskbarLab /f >nul 2>&1
powershell -NoProfile -Command "Remove-Item -LiteralPath ([Environment]::GetFolderPath('Programs')+'\TaskbarLab.lnk') -ErrorAction SilentlyContinue"
if exist "%AT%\taskbar-lab.exe" del "%AT%\taskbar-lab.exe"
if exist "%AT%\settings.ini" del "%AT%\settings.ini"
if exist "%AT%\session.ini" del "%AT%\session.ini"
del "%AT%\taskbar-lab.log" "%AT%\taskbar-lab.old.log" 2>nul
rem the folder goes only when nothing else is in it; this file deletes itself last
(del "%AT%\uninstall.cmd" & rmdir "%AT%") 2>nul
