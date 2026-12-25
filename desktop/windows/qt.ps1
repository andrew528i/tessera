param([Parameter(Mandatory)][string]$Target)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$arch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLower()
$version = '6.11.3-0-202610220312'
$kits = @{
    x64 = @{
        source = 'windows_x86/desktop/qt6_6113/qt6_6113_msvc2022_64/qt.qt6.6113.win64_msvc2022_64'
        archives = [ordered]@{
            'qtbase-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64' = '68be61b613b963daf206834fdcc57dd3b84baff3082e50679e5846ca4a7a8b86'
            'qtdeclarative-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64' = '7c1bb872495144f154d24931b0b58f817defbfd4099b0ac99372062bdfd2ac81'
            'qtsvg-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64' = 'e8c789e1a059601dd82114dd9560952891e7c8e94e1cb291166eb61d74800353'
            'd3dcompiler_47-x64' = 'be4292719fe0930c988236972bca7f5926db1342e1c85b247e1cef87b903fc9a'
        }
    }
    arm64 = @{
        source = 'windows_arm64/desktop/qt6_6113/qt6_6113/qt.qt6.6113.win64_msvc2022_arm64'
        archives = [ordered]@{
            'qtbase-Windows-Windows_11_23H2-MSVC2022-Windows-Windows_11_23H2-AARCH64' = 'bc9b963b0c2d2b0799ea60caf4b6c3a0819042f1b65638d16fdb429991642cf6'
            'qtdeclarative-Windows-Windows_11_23H2-MSVC2022-Windows-Windows_11_23H2-AARCH64' = '366e0583c087ef107af6e98f79b2d58d7ba5cf10130238cbaf3fad057a7cccad'
            'qtsvg-Windows-Windows_11_23H2-MSVC2022-Windows-Windows_11_23H2-AARCH64' = '57e09224a6252b3546b8f2957f599e289c6baa46ed5d4c8ec3b4cbbbb5a4dafa'
        }
    }
}
$kit = $kits[$arch]
if (-not $kit) { throw "there is no Qt here for $arch" }
$archives = $kit.archives
$source = "https://download.qt.io/online/qtsdkrepository/$($kit.source)"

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
