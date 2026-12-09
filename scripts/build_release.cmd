@echo off
rem Builds Namplivi's release products in the checkout this script is in and assembles them side by
rem side in build\release\: namplivi.exe, NampliviEngine.dll, Namplivi.vst3 with the licence texts
rem in its resources, LICENSE and THIRD-PARTY-LICENSES.txt. The acceptance binary, the installer and
rem the tester's zip all take their files there. The engine is built first, so that the executable
rem and the DLL come from the same sources.
rem wxWidgets gets release folders of its own, since its debug and release builds differ:
rem .cargo\config.toml names the debug ones and does not override variables already set. Both sit
rem under build\wx\ in this clone, or under NAMPLIVI_WX_ROOT when an optional
rem scripts\build_folders.cmd sets it to a folder several clones share. A wxDragon version bump
rem changes WX_VERSION here, the folders every Cargo configuration names, and the folder of the
rem release workflow's licence check. Prism has one folder for both profiles, which
rem .cargo\config.toml names.
setlocal
cd /d "%~dp0\.."
call scripts\build_engine.cmd Release
if errorlevel 1 exit /b 1
set "WX_VERSION=0.9.25"
set "CLONE=%CD:\=/%"
set "NAMPLIVI_WX_ROOT=%CLONE%/build/wx"
if exist scripts\build_folders.cmd call scripts\build_folders.cmd
set "WXWIDGETS_DIR=%NAMPLIVI_WX_ROOT%/%WX_VERSION%/release/wxWidgets"
set "WXWIDGETS_BUILD_DIR=%NAMPLIVI_WX_ROOT%/%WX_VERSION%/release/wxwidgets_cmake_build"
set "WXDRAGON_SYS_BUILD_DIR=%NAMPLIVI_WX_ROOT%/%WX_VERSION%/release/wxdragon_sys_cmake_build"
cargo build --release -p namplivi
if errorlevel 1 exit /b 1

set "OUT=build\release"
if exist "%OUT%" rmdir /s /q "%OUT%"
if exist "%OUT%" (
  echo %OUT% could not be emptied: a program may still run from it. 1>&2
  exit /b 1
)
mkdir "%OUT%"
copy /y target\release\namplivi.exe "%OUT%\" >nul || exit /b 1
copy /y build\cmake\Release\NampliviEngine.dll "%OUT%\" >nul || exit /b 1
robocopy build\cmake\Release\Namplivi.vst3 "%OUT%\Namplivi.vst3" /E /NJH /NJS /NFL /NDL /NP >nul
if errorlevel 8 exit /b 1
for %%f in (LICENSE THIRD-PARTY-LICENSES.txt) do (
  copy /y %%f "%OUT%\" >nul || exit /b 1
  copy /y %%f "%OUT%\Namplivi.vst3\Contents\Resources\" >nul || exit /b 1
)
echo Release products in %CD%\%OUT%
exit /b 0
