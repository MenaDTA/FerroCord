@echo off
setlocal
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust is not installed.
  echo Install Rust from https://rustup.rs and reopen this window.
  pause
  exit /b 1
)

echo Building FerroCord for Windows...
cargo build --release --locked --bin ferrocord
if errorlevel 1 (
  echo.
  echo Build failed. Check the error messages above.
  pause
  exit /b 1
)

echo.
echo Build successful:
echo %CD%\target\release\ferrocord.exe
pause
