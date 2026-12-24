param([Parameter(Mandatory)][string]$Target)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$source = 'https://download.qt.io/online/qtsdkrepository/windows_x86/desktop/qt6_6113/qt6_6113_msvc2022_64/qt.qt6.6113.win64_msvc2022_64'
$version = '6.11.3-0-202610220312'
$archives = [ordered]@{
    'qtbase-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64' = '68be61b613b963daf206834fdcc57dd3b84baff3082e50679e5846ca4a7a8b86'
    'qtdeclarative-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64' = '7c1bb872495144f154d24931b0b58f817defbfd4099b0ac99372062bdfd2ac81'
    'qtsvg-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64' = 'e8c789e1a059601dd82114dd9560952891e7c8e94e1cb291166eb61d74800353'
    'qttools-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64' = 'b519f552424d8c748ed37c6b3a7615d29a1e3920383ee8ccf9b2066998341c2c'
    'd3dcompiler_47-x64' = 'be4292719fe0930c988236972bca7f5926db1342e1c85b247e1cef87b903fc9a'
}

New-Item -ItemType Directory -Force $Target | Out-Null
foreach ($name in $archives.Keys) {
    $file = Join-Path $Target "$name.7z"
    Invoke-WebRequest "$source/$version$name.7z" -OutFile $file -MaximumRetryCount 5 -RetryIntervalSec 10
    $found = (Get-FileHash $file -Algorithm SHA256).Hash
    if ($found -ne $archives[$name]) { throw "$name.7z has SHA256 $found" }
    7z x -y "-o$Target" $file | Out-Null
    if ($LASTEXITCODE) { throw "cannot unpack $name.7z" }
    Remove-Item $file
}

$qmake = Get-ChildItem $Target -Recurse -Filter qmake.exe | Select-Object -First 1
if (-not $qmake) { throw 'the archives contain no qmake.exe' }
$bin = $qmake.DirectoryName
$root = Split-Path $bin
Get-ChildItem $Target -Recurse -Filter d3dcompiler_47.dll | Where-Object DirectoryName -ne $bin | Move-Item -Destination $bin
Set-Content (Join-Path $bin 'qt.conf') "[Paths]`nPrefix=.."
$config = Join-Path $root 'mkspecs/qconfig.pri'
(Get-Content $config) -replace '^QT_EDITION = .*', 'QT_EDITION = OpenSource' -replace '^QT_LICHECK = .*', 'QT_LICHECK =' | Set-Content $config
& $qmake.FullName -query QT_VERSION
if ($LASTEXITCODE) { throw 'qmake does not run' }
if ($env:GITHUB_ENV) {
    "QMAKE=$($qmake.FullName)" >> $env:GITHUB_ENV
    "QML_IMPORT_PATH=$(Join-Path $root 'qml')" >> $env:GITHUB_ENV
    $bin >> $env:GITHUB_PATH
}
