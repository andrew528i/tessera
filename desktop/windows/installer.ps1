param([Parameter(Mandatory)][string]$Programs, [Parameter(Mandatory)][string]$Target)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$inno = Join-Path ([IO.Path]::GetTempPath()) 'innosetup.exe'
Invoke-WebRequest 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe' -OutFile $inno -MaximumRetryCount 5 -RetryIntervalSec 10
$found = (Get-FileHash $inno -Algorithm SHA256).Hash
if ($found -ne 'a549929319f9120716677c685535ca4671e4b937b5fdc87e2585f32d8eb30e8c') { throw "Inno Setup has SHA256 $found" }
$folder = Join-Path ([IO.Path]::GetTempPath()) 'innosetup'
Start-Process $inno -ArgumentList '/VERYSILENT', '/CURRENTUSER', '/NORESTART', '/NOICONS', "/DIR=$folder" -Wait
$arch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLower()
$compiler = Join-Path $folder 'ISCC.exe'
New-Item -ItemType Directory -Force $Target | Out-Null
& $compiler /Qp "/DArch=$arch" "/DFiles=$((Resolve-Path $Programs).Path)" "/O$((Resolve-Path $Target).Path)" (Join-Path $PSScriptRoot 'tessera.iss')
if ($LASTEXITCODE) { throw 'the installer does not compile' }
& (Join-Path $PSScriptRoot 'scan.ps1') $Target

$setup = (Get-ChildItem $Target -Filter *.exe).FullName
$app = Join-Path $env:LOCALAPPDATA 'Programs\Tessera'
$hosts = 'HKCU:\Software\Google\Chrome\NativeMessagingHosts\dev.panzer.tessera', 'HKCU:\Software\Mozilla\NativeMessagingHosts\dev.panzer.tessera'
function Invoke-Quietly([string]$program) {
    $process = [Diagnostics.Process]::Start($program, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART')
    if (-not $process.WaitForExit(180000)) { throw "$program does not end" }
    if ($process.ExitCode) { throw "$program ended with code $($process.ExitCode)" }
}

Invoke-Quietly $setup
foreach ($key in $hosts) {
    $manifest = (Get-Item $key).GetValue('')
    $helper = Join-Path (Split-Path $manifest) (Get-Content -Raw $manifest | ConvertFrom-Json).path
    if (-not (Test-Path $helper)) { throw "$key leads to no program" }
}
Start-Process (Join-Path $app 'tessera-desktop.exe') -ArgumentList '--service'
Start-Sleep 10
$first = Get-Process tessera-desktop
Invoke-Quietly $setup
Start-Sleep 10
$second = Get-Process tessera-desktop
if ($first.Id -eq $second.Id) { throw 'the update left the old Tessera running' }
$vault = Join-Path $env:LOCALAPPDATA 'Tessera'
if (-not (Test-Path $vault)) { throw 'Tessera keeps no data where the uninstaller looks for it' }
Invoke-Quietly (Join-Path $app 'unins000.exe')
for ($wait = 0; $wait -lt 30 -and (Test-Path $app); $wait++) { Start-Sleep 1 }
if (Get-Process tessera-desktop, tesserad -ErrorAction SilentlyContinue) { throw 'the uninstaller left Tessera running' }
if (Test-Path $app) { throw "the uninstaller left files: $((Get-ChildItem $app -Recurse).Name -join ', ')" }
foreach ($key in $hosts) { if (Test-Path $key) { throw "the uninstaller left $key" } }
if (-not (Test-Path $vault)) { throw 'the uninstaller deleted the vault without asking' }
"::notice title=$(Split-Path -Leaf $setup)::SHA-256 $((Get-FileHash $setup -Algorithm SHA256).Hash.ToLower())"
"installed, updated while running, and removed without touching the vault: $([Math]::Round((Get-Item $setup).Length / 1MB)) MB"
