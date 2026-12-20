@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"

rem KitMidia - build release + instalador NSIS + SHA-256.
rem Uso: deploy.bat            (so gera os arquivos em dist-deploy\)
rem      deploy.bat release    (tambem publica a release no GitHub, se o gh existir)

set "VERSION="
for /f "usebackq delims=" %%v in (`node -p "require('./src-tauri/tauri.conf.json').version"`) do set "VERSION=%%v"
if not defined VERSION (
  echo [erro] nao consegui ler a versao em src-tauri\tauri.conf.json
  exit /b 1
)
echo KitMidia v%VERSION%

echo [1/4] Build release + instalador NSIS...
call npm run app:build
if errorlevel 1 (
  echo [erro] o build falhou.
  exit /b 1
)

echo [2/4] Copiando artefatos para dist-deploy...
if exist "dist-deploy" rmdir /s /q "dist-deploy"
mkdir "dist-deploy"
copy /y "src-tauri\target\release\kitmidia.exe" "dist-deploy\KitMidia.exe" >nul
if errorlevel 1 (
  echo [erro] kitmidia.exe nao encontrado em src-tauri\target\release.
  exit /b 1
)
for %%f in ("src-tauri\target\release\bundle\nsis\KitMidia_%VERSION%_x64-setup.exe") do set "SETUP=%%~ff"
if defined SETUP (
  copy /y "!SETUP!" "dist-deploy\" >nul
) else (
  echo [aviso] instalador NSIS nao encontrado em src-tauri\target\release\bundle\nsis.
)

echo [3/4] Gerando SHA-256...
for %%f in ("dist-deploy\KitMidia.exe") do (
  for /f "usebackq delims=" %%h in (`powershell -NoProfile -Command "(Get-FileHash -Algorithm SHA256 '%%~ff').Hash.ToLower()"`) do >"dist-deploy\KitMidia.exe.sha256" echo %%h
)
if defined SETUP (
  for %%f in ("dist-deploy\KitMidia_%VERSION%_x64-setup.exe") do (
    for /f "usebackq delims=" %%h in (`powershell -NoProfile -Command "(Get-FileHash -Algorithm SHA256 '%%~ff').Hash.ToLower()"`) do >"dist-deploy\KitMidia_%VERSION%_x64-setup.exe.sha256" echo %%h
  )
)
type "dist-deploy\KitMidia.exe.sha256"

if /i "%~1"=="release" goto :release
echo [4/4] Publicacao no GitHub nao pedida (use: deploy.bat release).
goto :fim

:release
where gh >nul 2>nul
if errorlevel 1 (
  echo [erro] gh nao encontrado no PATH; instale o GitHub CLI para publicar.
  exit /b 1
)
echo [4/4] Publicando a release v%VERSION%...
set "FILES=dist-deploy\KitMidia.exe dist-deploy\KitMidia.exe.sha256"
if defined SETUP set "FILES=%FILES% dist-deploy\KitMidia_%VERSION%_x64-setup.exe dist-deploy\KitMidia_%VERSION%_x64-setup.exe.sha256"
gh release create "v%VERSION%" %FILES% --title "KitMidia v%VERSION%" --notes "KitMidia v%VERSION% (Tauri 2 + Rust). Instalador NSIS: KitMidia_%VERSION%_x64-setup.exe"
if errorlevel 1 exit /b 1
echo Release v%VERSION% publicada.

:fim
echo.
echo Pronto. Arquivos em dist-deploy\:
dir /b "dist-deploy"
endlocal
