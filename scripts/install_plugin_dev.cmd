@echo off
rem Development install of the VST3 plugin, outside the installer: copies the plugin bundle into the
rem standard VST3 folder, copies the engine's DLL beside the given application, which looks for it
rem in its own folder, and writes the application's path where the plugin looks for it. It builds
rem nothing. The bundle and the DLL are those scripts\build_release.cmd assembled in build\release\,
rem licence texts included, otherwise those scripts\build_engine.cmd built in build\cmake\Release\,
rem which carry no licence texts.
rem Usage: install_plugin_dev.cmd path\to\namplivi.exe
rem NAMPLIVI_VST3_DIR, when set, replaces the VST3 folder: Windows gives every process its own
rem CommonProgramFiles, so that variable cannot redirect it.
setlocal
if "%~1"=="" (
  echo Usage: install_plugin_dev.cmd path\to\namplivi.exe
  echo Installs the plugin, copies NampliviEngine.dll beside that application and records its path for the plugin.
  exit /b 2
)
if not exist "%~f1" goto no_application
if exist "%~f1\" goto no_application
set "APP=%~f1"
cd /d "%~dp0\.."
set "BUILT=build\release"
if not exist "%BUILT%\Namplivi.vst3" set "BUILT=build\cmake\Release"
if not exist "%BUILT%\Namplivi.vst3" (
  echo Plugin bundle not found in build\release\ nor in build\cmake\Release\. Run scripts\build_release.cmd or scripts\build_engine.cmd first.
  exit /b 1
)
if not exist "%BUILT%\NampliviEngine.dll" (
  echo NampliviEngine.dll not found in %BUILT%\.
  exit /b 1
)
set "VST3=%NAMPLIVI_VST3_DIR%"
if "%VST3%"=="" set "VST3=%CommonProgramFiles%\VST3"
if not exist "%VST3%" mkdir "%VST3%"
robocopy "%BUILT%\Namplivi.vst3" "%VST3%\Namplivi.vst3" /MIR /NJH /NJS /NFL /NDL /NP >nul
if errorlevel 8 (
  echo Copy failed: a host may still have the plugin loaded.
  exit /b 1
)
for %%A in ("%APP%") do set "APP_DIR=%%~dpA"
copy /y "%BUILT%\NampliviEngine.dll" "%APP_DIR%" >nul
if errorlevel 1 (
  echo Copy of NampliviEngine.dll beside %APP% failed: the application may still be running.
  exit /b 1
)
reg add "HKCU\Software\Namplivi" /v ApplicationPath /t REG_SZ /d "%APP%" /f >nul
if errorlevel 1 exit /b 1
echo Plugin installed in %VST3%\Namplivi.vst3, NampliviEngine.dll copied beside %APP%, application path recorded.
exit /b 0

:no_application
echo No application at %~1: give the path of namplivi.exe.
exit /b 2