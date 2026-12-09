@echo off
rem Builds the engine, the VST3 plugin and their C++ tests from the root CMakeLists.txt into
rem build\cmake\<configuration>\, with Ninja and clang-cl.
rem Usage: build_engine.cmd [Release | ReleaseAsserts | Asan], Release by default.
rem Visual Studio is found by vswhere, whose folder Microsoft fixes whatever folder Visual Studio
rem itself is installed in; a 2022 install (version 17) comes first, the toolchain the engine is
rem built and measured with. clang-cl is LLVM's, from the folder its installer records in the
rem registry, else the one on the PATH, else the one Visual Studio ships.
setlocal
cd /d "%~dp0\.."
set "VSWHERE_DIR=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer"
if not exist "%VSWHERE_DIR%\vswhere.exe" goto no_vswhere
rem Through the PATH: a quoted path with parentheses breaks the command of a for /f.
set "PATH=%VSWHERE_DIR%;%PATH%"
set "VS="
for /f "usebackq delims=" %%d in (`vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -version [17.0^,18.0^) -property installationPath`) do set "VS=%%d"
if not defined VS for /f "usebackq delims=" %%d in (`vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VS=%%d"
if not defined VS goto no_vs
call "%VS%\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 exit /b 1

set "LLVM="
rem The value's name is localized ("(Default)"): the folder is what follows REG_SZ.
for %%v in (32 64) do if not defined LLVM for /f "delims=" %%a in ('reg query "HKLM\SOFTWARE\LLVM\LLVM" /ve /reg:%%v 2^>nul ^| findstr /c:"REG_SZ"') do set "LLVM=%%a"
if defined LLVM set "LLVM=%LLVM:*REG_SZ=%"
if defined LLVM for /f "tokens=*" %%a in ("%LLVM%") do set "LLVM=%%a"
if defined LLVM if exist "%LLVM%\bin\clang-cl.exe" goto llvm_found
set "LLVM="
where /q clang-cl && goto clang_ready
if not exist "%VS%\VC\Tools\Llvm\x64\bin\clang-cl.exe" goto no_clang
set "LLVM=%VS%\VC\Tools\Llvm\x64"
:llvm_found
set "PATH=%LLVM%\bin;%PATH%"
:clang_ready

set "NAMPLIVI_CONFIG=%~1"
if "%NAMPLIVI_CONFIG%"=="" set "NAMPLIVI_CONFIG=Release"
set "NAMPLIVI_TYPE=%NAMPLIVI_CONFIG%"
set "NAMPLIVI_FLAGS=-DNAMPLIVI_ASAN=OFF -DNAMPLIVI_ASSERTS=OFF"
if "%NAMPLIVI_CONFIG%"=="ReleaseAsserts" set "NAMPLIVI_TYPE=Release"
if "%NAMPLIVI_CONFIG%"=="ReleaseAsserts" set "NAMPLIVI_FLAGS=-DNAMPLIVI_ASAN=OFF -DNAMPLIVI_ASSERTS=ON"
if "%NAMPLIVI_CONFIG%"=="Asan" set "NAMPLIVI_TYPE=RelWithDebInfo"
if "%NAMPLIVI_CONFIG%"=="Asan" set "NAMPLIVI_FLAGS=-DNAMPLIVI_ASAN=ON -DNAMPLIVI_ASSERTS=ON"
cmake -G Ninja -S . -B build/cmake/%NAMPLIVI_CONFIG% -DCMAKE_BUILD_TYPE=%NAMPLIVI_TYPE% -DCMAKE_C_COMPILER=clang-cl -DCMAKE_CXX_COMPILER=clang-cl -DCMAKE_CXX_FLAGS="/Zc:__cplusplus /utf-8 /EHsc /arch:AVX2" %NAMPLIVI_FLAGS%
if errorlevel 1 exit /b 1
rem NAMPLIVI_ENGINE_TARGETS, when set, names the only CMake targets built, separated by spaces: the
rem release workflow builds what it ships without the C++ tests.
set "NAMPLIVI_TARGETS="
if defined NAMPLIVI_ENGINE_TARGETS set "NAMPLIVI_TARGETS=--target %NAMPLIVI_ENGINE_TARGETS%"
cmake --build build/cmake/%NAMPLIVI_CONFIG% --parallel 4 %NAMPLIVI_TARGETS%
exit /b %errorlevel%

:no_vswhere
echo "%VSWHERE_DIR%\vswhere.exe" is missing: install Visual Studio Build Tools with the C++ workload. 1>&2
exit /b 1

:no_vs
echo vswhere found no Visual Studio with the C++ x64 tools. 1>&2
exit /b 1

:no_clang
echo clang-cl not found: install LLVM, or Visual Studio's C++ Clang tools. 1>&2
exit /b 1
