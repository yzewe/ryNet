@echo off
setlocal
if not defined RYNET_SIGN exit /b 0
set "FILE=%~f1"
set "LOG=%TEMP%\ryNet-verify.log"
where /q signtool || for /f "delims=" %%i in ('dir /b /s "%ProgramFiles(x86)%\Windows Kits\10\bin\signtool.exe" 2^>nul ^| findstr /i x64') do set "PATH=%%~dpi;%PATH%"
where /q signtool || (echo signtool.exe is missing & exit /b 1)
setlocal enabledelayedexpansion
if "!RYNET_SIGN:$f=!"=="!RYNET_SIGN!" (echo RYNET_SIGN has no $f for the file & exit /b 1)
attrib -r "!FILE!"
call %RYNET_SIGN:$f="!FILE!"% || (echo not signed: !FILE!& exit /b 1)
signtool verify /pa /tw /v "!FILE!" >"!LOG!" 2>&1 || (type "!LOG!" & exit /b 1)
findstr /c:"(sha256)" "!LOG!" >nul || (echo not a sha-256 signature: !FILE!& exit /b 1)
del "!LOG!"
echo signed: !FILE!
