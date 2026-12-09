@echo off
rem Builds Namplivi's installer, build\installer\namplivi_setup.exe, in the checkout this script is
rem in: the release products of scripts\build_release.cmd, then Inno Setup's compiler on
rem installer\namplivi.iss, which reads them in build\release\, with the version Cargo reads in the
rem workspace manifest. It installs nothing on this machine. The compiler is named by its full path,
rem never found through the PATH.
setlocal
cd /d "%~dp0\.."
set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" goto no_compiler

call scripts\build_release.cmd
if errorlevel 1 exit /b 1

rem Cargo writes the package as `<path>#<version>`, or `<path>#<name>@<version>`.
set VERSION=
for /f "tokens=2 delims=#" %%v in ('cargo pkgid -p namplivi') do set VERSION=%%v
for /f "tokens=2 delims=@" %%v in ("%VERSION%") do set VERSION=%%v
if "%VERSION%"=="" goto no_version

"%ISCC%" /Qp /DAppVersion=%VERSION% "/DRelease=%CD%\build\release" installer\namplivi.iss
exit /b %errorlevel%

:no_compiler
echo "%ISCC%" is missing: install Inno Setup 6.7.4 for all users, in its default folder. 1>&2
exit /b 1

:no_version
echo cargo pkgid -p namplivi gave no version. 1>&2
exit /b 1
