param([Parameter(Mandatory)][string]$Target)

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '../..')

New-Item -ItemType Directory -Force $Target | Out-Null
foreach ($program in 'target/release/tesserad.exe', 'target/release/tessera.exe', 'target/release/tessera-browser-host.exe', 'desktop/target/release/tessera-desktop.exe') {
    Copy-Item (Join-Path $root $program) $Target
}
windeployqt --release --no-translations --no-compiler-runtime --no-opengl-sw --qmldir (Join-Path $root 'desktop/qml') (Join-Path $Target 'tessera-desktop.exe')
if ($LASTEXITCODE) { throw 'windeployqt failed' }

$studio = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -property installationPath
$runtime = Get-ChildItem "$studio/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
if (-not $runtime) { throw 'the redistributable Visual C++ files are missing' }
foreach ($library in 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll', 'msvcp140_1.dll', 'msvcp140_2.dll') {
    Copy-Item (Join-Path $runtime $library) $Target
}
$size = (Get-ChildItem $Target -Recurse -File | Measure-Object Length -Sum).Sum
"packaged $((Get-ChildItem $Target -Recurse -File).Count) files, $([Math]::Round($size / 1MB)) MB"
