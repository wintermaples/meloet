@echo off
rem Runs one bash command line in Git Bash from the repository's root, with scripts/env.sh sourced.
rem For VS Code's tasks and launch configurations on Windows: scripts\win-bash.cmd "cd ui && npm run dev"
setlocal
set "GITEXEC="
for /f "delims=" %%i in ('git --exec-path 2^>nul') do set "GITEXEC=%%i"
if not defined GITEXEC echo win-bash: git is not on PATH (Git for Windows is needed) 1>&2 & exit /b 1
set "GITEXEC=%GITEXEC:/=\%"
set "BASH=%GITEXEC%\..\..\..\bin\bash.exe"
if not exist "%BASH%" echo win-bash: no bash.exe at %BASH% 1>&2 & exit /b 1
cd /d "%~dp0.."
"%BASH%" -c "source scripts/env.sh && %~1"
exit /b %ERRORLEVEL%
