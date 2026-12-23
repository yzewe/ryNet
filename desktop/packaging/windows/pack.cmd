@echo off
setlocal
set "APP=%~f1"
set "VER=%~2"
set "OUT=%~f3"
set "SRC=%~dp0."
set "B=%TEMP%\ryNet-installers"
set "FLAGS="
set "INNO="
if /i "%~4"=="service" (set "FLAGS=-dService=1" & set "INNO=/DService")
if defined RYNET_SIGN set INNO=%INNO% /DSign "/Ssign=%ComSpec% /d /c call $q%~dp0sign.cmd$q $f"
for %%i in ("%~dp0..\..\..\..") do set "PATH=%%~fi\tools\wix;%%~fi\tools\inno;%PATH%"
if not exist "%APP%\rynet.exe" exit /b 1
if not exist "%APP%\rynet-core.exe" exit /b 1
if exist "%APP%\data" exit /b 1
if exist "%B%" rmdir /s /q "%B%"
mkdir "%B%\portable\ryNet\data"
if not exist "%OUT%" mkdir "%OUT%"
for %%i in ("%APP%\rynet*.exe") do call "%~dp0sign.cmd" "%%i" || exit /b 1

heat dir "%APP%" -nologo -cg AppFiles -dr INSTALLDIR -gg -g1 -srd -sreg -scom -sfrag -var var.Src -out "%B%\files.wxs" || exit /b 1
candle -nologo -arch x64 -ext WixUtilExtension %FLAGS% "-dVersion=%VER%" "-dSrc=%APP%" "-dIco=%SRC%\rynet.ico" ^
    -out "%B%\\" "%SRC%\rynet.wxs" "%B%\files.wxs" || exit /b 1
light -nologo -sval -spdb -ext WixUtilExtension -ext WixUIExtension -cultures:en-us -out "%OUT%\ryNet-%VER%.msi" "%B%\rynet.wixobj" "%B%\files.wixobj" || exit /b 1
call "%~dp0sign.cmd" "%OUT%\ryNet-%VER%.msi" || exit /b 1

ISCC /Q %INNO% "/DAppVersion=%VER%" "/DSrc=%APP%" "/DOut=%OUT%" "%SRC%\rynet.iss" || exit /b 1

xcopy /e /q /y "%APP%\*" "%B%\portable\ryNet\" >nul || exit /b 1
> "%B%\portable\ryNet\data\README.txt" echo Portable ryNet keeps its settings, subscriptions and logs in this folder.
if exist "%OUT%\ryNet-%VER%-portable.zip" del "%OUT%\ryNet-%VER%-portable.zip"
tar -a -c -f "%OUT%\ryNet-%VER%-portable.zip" -C "%B%\portable" ryNet || exit /b 1
rmdir /s /q "%B%"
dir /b "%OUT%\ryNet-%VER%*"
