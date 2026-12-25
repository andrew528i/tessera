param([Parameter(Mandatory)][string]$Programs, [Parameter(Mandatory)][string]$Shots)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
New-Item -ItemType Directory -Force $Shots | Out-Null
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
$program = (Resolve-Path (Join-Path $Programs 'tessera-desktop.exe')).Path

function Save-Screen([string]$name) {
    $bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $picture = [System.Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $picture.Save((Join-Path (Resolve-Path $Shots).Path "$name.png"))
}

$desktop = Start-Process $program -PassThru -RedirectStandardError (Join-Path $Shots 'desktop.log')
Start-Sleep 15
if ($desktop.HasExited) { Get-Content (Join-Path $Shots 'desktop.log'); throw "Tessera Desktop ended with code $($desktop.ExitCode)" }
Save-Screen 'first-start'
$daemon = Get-CimInstance Win32_Process -Filter "Name = 'tesserad.exe'"
if ($daemon.ParentProcessId -ne $desktop.Id) { throw 'the daemon is not a child of Tessera Desktop' }
Start-Process $program -ArgumentList '--quick' -Wait
Start-Sleep 5
Save-Screen 'quick'
Stop-Process -Force $desktop
Start-Sleep 3
if (Get-Process tesserad -ErrorAction SilentlyContinue) { throw 'the daemon outlived Tessera Desktop' }
Get-Content (Join-Path $Shots 'desktop.log')
'started, showed the quick window, and took the daemon with it when it was killed'
