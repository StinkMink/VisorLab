@echo off
setlocal
cd /d "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust Cargo not found. Install Rust and the Microsoft C++ build tools.
  exit /b 1
)
if not exist "data\hero-metadata.json" (
  echo Missing data\hero-metadata.json
  exit /b 1
)
if not exist "data\visor-profile.json" (
  echo Missing data\visor-profile.json
  exit /b 1
)
if not exist "Dataset\CharacterDatabase-filtered.zip" (
  echo Missing Dataset\CharacterDatabase-filtered.zip
  exit /b 1
)
cargo build --release
if errorlevel 1 exit /b 1
if not exist "target\release\data" mkdir "target\release\data"
if not exist "target\release\Dataset" mkdir "target\release\Dataset"
copy /Y "data\hero-metadata.json" "target\release\data\hero-metadata.json" >nul
if errorlevel 1 exit /b 1
rem Preserve an existing user-edited profile in the release directory.
if not exist "target\release\data\visor-profile.json" (
  copy /Y "data\visor-profile.json" "target\release\data\visor-profile.json" >nul
  if errorlevel 1 exit /b 1
)
copy /Y "Dataset\CharacterDatabase-filtered.zip" "target\release\Dataset\CharacterDatabase-filtered.zip" >nul
if errorlevel 1 exit /b 1
echo.
echo Build complete: target\release\visor-lab.exe
echo Run from target\release so the bundled data paths resolve.
exit /b 0
