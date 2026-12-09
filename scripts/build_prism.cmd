@echo off
rem Builds the Prism C++ library once, into the folder .cargo\config.toml hands to prism-sys through
rem PRISM_LIB_DIR: build\prism\<version>\ in this clone, or under NAMPLIVI_PRISM_ROOT when it names
rem a folder several clones share. prism-sys then
rem links that library instead of compiling Prism in target\. Run it once, before the first cargo
rem build that needs it, and never two at once. Running it again rebuilds nothing that is up to date.
rem
rem It configures the sources prism-sys ships with exactly as prism-sys's build script does in a
rem release cargo build: the same generator, flags, CRT and static library. Debug and release cargo
rem builds link the same library. A prismer bump changes PRISM_VERSION here and the folder every
rem Cargo configuration names.
setlocal
cd /d "%~dp0\.."
rem Visual Studio is found by vswhere, whose folder Microsoft fixes whatever folder Visual Studio
rem itself is installed in; a 2022 install (version 17) comes first, as for the engine: a folder
rem already configured keeps its generator, and CMake refuses another one there.
set "PATH=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer;%PATH%"
set "VS_QUERY=-latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64"
set "VS_PATH="
set "VS_MAJOR="
for /f "usebackq delims=" %%p in (`vswhere %VS_QUERY% -version [17.0^,18.0^) -property installationPath`) do set "VS_PATH=%%p"
if defined VS_PATH set "VS_MAJOR=17"
if not defined VS_PATH for /f "usebackq delims=" %%p in (`vswhere %VS_QUERY% -property installationPath`) do set "VS_PATH=%%p"
if not defined VS_MAJOR for /f "usebackq tokens=1 delims=." %%v in (`vswhere %VS_QUERY% -property installationVersion`) do set "VS_MAJOR=%%v"
if not defined VS_PATH (
	echo No Visual Studio with the x64 C++ tools is installed. 1>&2
	exit /b 1
)
rem The CMake on the PATH builds Prism, not the older one a Visual Studio may ship and vcvars64.bat
rem puts first: Prism asks for the C23 dialect, which CMake 3.31 does not know for MSVC.
set "CMAKE_DIR="
for /f "delims=" %%c in ('where cmake 2^>nul') do if not defined CMAKE_DIR set "CMAKE_DIR=%%~dpc"
call "%VS_PATH%\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 exit /b 1
if defined CMAKE_DIR set "PATH=%CMAKE_DIR%;%PATH%"
if not defined VCToolsInstallDir (
	echo vcvars64.bat of "%VS_PATH%" set no C++ tools folder. 1>&2
	exit /b 1
)
rem Prism's screen reader backends include ATL, a component apart from the C++ tools.
if not exist "%VCToolsInstallDir%atlmfc\include\atlbase.h" (
	echo The Visual Studio at "%VS_PATH%" lacks the ATL component, Microsoft.VisualStudio.Component.VC.ATL. 1>&2
	exit /b 1
)
rem CMake names its generators after the major version and the year: the one of this installation
rem is read from CMake's own list, and CMAKE_GENERATOR_INSTANCE keeps CMake from picking another
rem installation of the same major version, as CMake records it, with forward slashes.
set "VS_INSTANCE=%VS_PATH:\=/%"
set "VS_GENERATOR="
for /f "usebackq delims=" %%g in (`powershell -NoProfile -Command "(cmake -E capabilities | ConvertFrom-Json).generators.name | Where-Object { $_ -match '^Visual Studio %VS_MAJOR% ' }"`) do set "VS_GENERATOR=%%g"
if not defined VS_GENERATOR (
	echo This CMake has no generator for Visual Studio %VS_MAJOR%. 1>&2
	exit /b 1
)
set "PRISM_VERSION=0.1.7"
set "CLONE=%CD:\=/%"
set "NAMPLIVI_PRISM_ROOT=%CLONE%/build/prism"
if exist scripts\build_folders.cmd call scripts\build_folders.cmd
set "PRISM_ROOT=%NAMPLIVI_PRISM_ROOT%/%PRISM_VERSION%"
set "PRISM_SRC="
for /f "usebackq delims=" %%d in (`powershell -NoProfile -Command "(cargo metadata --format-version 1 | ConvertFrom-Json).packages | Where-Object { $_.name -eq 'prism-sys' -and $_.version -eq '%PRISM_VERSION%' } | ForEach-Object { Split-Path $_.manifest_path }"`) do set "PRISM_SRC=%%d\prism"
if not exist "%PRISM_SRC%\CMakeLists.txt" (
	echo prism-sys %PRISM_VERSION% is not in Cargo.lock, or its sources are missing. 1>&2
	exit /b 1
)
set "PRISM_FLAGS= -nologo -MD -Brepro -W0"
cmake -S "%PRISM_SRC%" -B "%PRISM_ROOT%/build" -G "%VS_GENERATOR%" -A x64 -T host=x64 ^
	-DCMAKE_GENERATOR_INSTANCE="%VS_INSTANCE%" ^
	-DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="%PRISM_ROOT%" ^
	-DBUILD_SHARED_LIBS=OFF -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreadedDLL ^
	-DCMAKE_C_FLAGS="%PRISM_FLAGS%" -DCMAKE_C_FLAGS_RELEASE="%PRISM_FLAGS%" ^
	-DCMAKE_CXX_FLAGS="%PRISM_FLAGS%" -DCMAKE_CXX_FLAGS_RELEASE="%PRISM_FLAGS%" ^
	-DCMAKE_ASM_FLAGS="%PRISM_FLAGS%" -DCMAKE_ASM_FLAGS_RELEASE="%PRISM_FLAGS%"
if errorlevel 1 exit /b 1
cmake --build "%PRISM_ROOT%/build" --target install --config Release --parallel
exit /b %errorlevel%
