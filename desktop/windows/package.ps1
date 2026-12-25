param([Parameter(Mandatory)][string]$Target)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = Resolve-Path (Join-Path $PSScriptRoot '../..')

New-Item -ItemType Directory -Force $Target | Out-Null
foreach ($program in 'target/release/tesserad.exe', 'target/release/tessera.exe', 'target/release/tessera-browser-host.exe', 'desktop/target/release/tessera-desktop.exe') {
    Copy-Item (Join-Path $root $program) $Target
    $about = (Get-Item (Join-Path $root $program)).VersionInfo
    if ($about.ProductName -ne 'Tessera' -or -not $about.ProductVersion) { throw "$program carries no version" }
}
$desktop = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Join-Path $Target 'tessera-desktop.exe')))
$garbled = -join [char[]](0xE2, 0, 0xAC, 0x20, 0xA6, 0)
if ($desktop.IndexOf($garbled, [StringComparison]::Ordinal) -ge 0) { throw 'texts in tessera-desktop.exe were read in the wrong code page' }
windeployqt --release --svg --no-translations --no-compiler-runtime --no-opengl-sw --qmldir (Join-Path $root 'desktop/qml') (Join-Path $Target 'tessera-desktop.exe')
if ($LASTEXITCODE) { throw 'windeployqt failed' }
foreach ($unused in 'qmltooling', 'qml/QtTest', 'Qt6Test.dll', 'Qt6QuickTest.dll') {
    Remove-Item -Recurse -ErrorAction SilentlyContinue (Join-Path $Target $unused)
}
foreach ($plugin in 'imageformats/qsvg.dll', 'platforms/qwindows.dll', 'styles', 'qml/QtQuick/Controls/Basic') {
    if (-not (Test-Path (Join-Path $Target $plugin))) { throw "windeployqt left out $plugin" }
}

$arch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLower()
$studio = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -property installationPath
$runtime = Get-ChildItem "$studio/VC/Redist/MSVC/*/$arch/Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
if (-not $runtime) { throw 'the redistributable Visual C++ files are missing' }
foreach ($library in 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll', 'msvcp140_1.dll', 'msvcp140_2.dll') {
    Copy-Item (Join-Path $runtime $library) $Target
}

foreach ($browser in 'chromium', 'firefox') {
    (Get-Content -Raw (Join-Path $root "extension/host/$browser.json")).Replace('@HOST@', 'tessera-browser-host.exe') | Set-Content -NoNewline (Join-Path $Target "$browser.json")
}
python (Join-Path $root 'extension/tests/signed.py') --release
if ($LASTEXITCODE) { throw 'the signed extension does not fit the source' }
Copy-Item (Join-Path $root 'extension/signed/tessera-firefox.xpi') $Target

$licenses = New-Item -ItemType Directory -Force (Join-Path $Target 'licenses')
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $licenses 'MIT.txt')
Copy-Item (Join-Path $root 'desktop/LICENSE') (Join-Path $licenses 'GPL-3.0.txt')
Copy-Item (Join-Path $PSScriptRoot 'LGPL-3.0.txt') $licenses
Set-Content (Join-Path $licenses 'README.txt') @'
Tessera Desktop is free software under the GNU General Public License 3.0 or later (GPL-3.0.txt).
Its background program, command line and browser helper are under the MIT License (MIT.txt).
Source code: https://github.com/andrew528i/tessera

Qt 6.11.3 is used under the GNU Lesser General Public License 3.0 (LGPL-3.0.txt). Its libraries are the separate Qt6*.dll files, which you may replace.
Source code: https://download.qt.io/official_releases/qt/6.11/6.11.3/single/

The Noto Sans fonts are used under the SIL Open Font License 1.1 (fonts\OFL.txt).
'@

$fonts = New-Item -ItemType Directory -Force (Join-Path $Target 'fonts')
$noto = 'https://raw.githubusercontent.com/notofonts/notofonts.github.io/5b8d3fe826672e27798b74bb5216d58eb9cb554a/fonts/NotoSans/hinted/ttf'
$files = [ordered]@{
    "$noto/NotoSans-Regular.ttf" = '478c558ea716033cd60c03438f628dfa75694dcf6b5f6d505a2f05fd2b4f3823'
    "$noto/NotoSans-Italic.ttf" = '467e3f89eeca4108bb8710a2b9e0cf2281ac56d5b0609211a83776d0505eecb5'
    "$noto/NotoSans-Medium.ttf" = '635d93d1131d791f2576de90b3bb0f7cdf61929906e8420a61b5f7f8e76420bb'
    "$noto/NotoSans-SemiBold.ttf" = 'a4e91fd530ac2b4ef5367240144ff37d7d65d66cf76f2e9a2187b93c676f92d0'
    "$noto/NotoSans-Bold.ttf" = '1df075a380fc7cb898acf64c1f7b3b4dd780de3caa860178bf929de35817a913'
    "$noto/NotoSans-BoldItalic.ttf" = '1b602a9d6353be42c91df097a4857b69fa2696f26703d7a33b54a15d87c2622c'
    'https://raw.githubusercontent.com/notofonts/latin-greek-cyrillic/2c06cdbe75ce8e1666e67d4cde87fc84c8b22ff3/OFL.txt' = 'cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a'
}
foreach ($address in $files.Keys) {
    $file = Join-Path $fonts (Split-Path $address -Leaf)
    Invoke-WebRequest $address -OutFile $file -MaximumRetryCount 5 -RetryIntervalSec 10
    $found = (Get-FileHash $file -Algorithm SHA256).Hash
    if ($found -ne $files[$address]) { throw "$address has SHA256 $found" }
}

$size = (Get-ChildItem $Target -Recurse -File | Measure-Object Length -Sum).Sum
"packaged $((Get-ChildItem $Target -Recurse -File).Count) files, $([Math]::Round($size / 1MB)) MB"
