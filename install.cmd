@echo off
rem Copies TaskbarLab to the user's own folder, adds it to the Start menu and starts it.
setlocal
for /f "tokens=2 delims=:" %%c in ('chcp') do set "PAGE=%%c"
chcp 65001 >nul
set "TO=%USERPROFILE%\TaskbarLab"
if not exist "%~dp0taskbar-lab.exe" (
  echo taskbar-lab.exe is missing. Unpack the whole zip first.
  echo 找不到 taskbar-lab.exe。请先解压整个压缩包。
  echo 找不到 taskbar-lab.exe。請先解壓縮整個壓縮檔。
  goto failed
)
if not exist "%TO%" mkdir "%TO%"
start "" /wait "%~dp0taskbar-lab.exe" stop
ping -n 3 127.0.0.1 >nul
copy /y "%~dp0taskbar-lab.exe" "%TO%\" >nul
if errorlevel 1 (
  echo Could not copy the program. Is it still running?
  echo 无法复制程序。它是不是还在运行？
  echo 無法複製程式。它是不是還在執行？
  goto failed
)
copy /y "%~dp0uninstall.cmd" "%TO%\" >nul
powershell -NoProfile -Command "$s=(New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath('Programs')+'\TaskbarLab.lnk'); $s.TargetPath=$env:USERPROFILE+'\TaskbarLab\taskbar-lab.exe'; $s.Save()"
start "" "%TO%\taskbar-lab.exe"
chcp %PAGE% >nul
exit /b 0

:failed
pause
chcp %PAGE% >nul
exit /b 1
