param([Parameter(Mandatory)][string]$Programs, [Parameter(Mandatory)][string]$Shots)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
New-Item -ItemType Directory -Force $Shots | Out-Null
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
$packaged = (Get-ChildItem $Programs -Recurse -File | Sort-Object FullName | ForEach-Object { "$($_.FullName) $($_.Length)" }) -join "`n"
$program = (Resolve-Path (Join-Path $Programs 'tessera-desktop.exe')).Path

New-NetFirewallRule -DisplayName 'Tessera under test' -Direction Inbound -Action Allow -Program (Resolve-Path (Join-Path $Programs 'tesserad.exe')).Path | Out-Null

function Save-Screen([string]$name) {
    $bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $picture = [System.Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $picture.Save((Join-Path (Resolve-Path $Shots).Path "$name.png"))
    $edges = [System.Drawing.Rectangle]::Empty
    [Look.Native]::GetWindowRect([Look.Native]::GetForegroundWindow(), [ref]$edges) | Out-Null
    $seen = [System.Drawing.Rectangle]::Intersect($bounds, [System.Drawing.Rectangle]::FromLTRB($edges.X, $edges.Y, $edges.Width, $edges.Height))
    if ($seen.Width -gt 0) { $picture.Clone($seen, $picture.PixelFormat).Save((Join-Path (Resolve-Path $Shots).Path "$name-window.png")) }
}

Add-Type -Name Native -Namespace Look -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out System.Drawing.Rectangle place);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
'@ -ReferencedAssemblies System.Drawing.Primitives
[Look.Native]::SetProcessDPIAware() | Out-Null
(New-Object -ComObject Shell.Application).MinimizeAll()

function Measure-Middle([Diagnostics.Process]$process, [string]$when) {
    for ($wait = 0; $wait -lt 120; $wait++) {
        $process.Refresh()
        if ($process.HasExited) { throw "$when`: Tessera ended with code $($process.ExitCode)" }
        if ($process.MainWindowHandle -ne 0) { break }
        Start-Sleep -Milliseconds 500
    }
    if ($process.MainWindowHandle -eq 0) { throw "$when`: there is no window" }
    $edges = [System.Drawing.Rectangle]::Empty
    [Look.Native]::GetWindowRect($process.MainWindowHandle, [ref]$edges) | Out-Null
    $room = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    $across = ($edges.X + $edges.Width) / 2 - ($room.Left + $room.Width / 2)
    $down = ($edges.Y + $edges.Height) / 2 - ($room.Top + $room.Height / 2)
    "$when`: window $($edges.X),$($edges.Y) to $($edges.Width),$($edges.Height), away from the middle by $across and $down"
    if ([Math]::Abs($across) -gt 16 -or [Math]::Abs($down) -gt 16) { "::warning::$when`: the window is $across to the right of the middle and $down below it" }
}

function Push-Button([Diagnostics.Process]$process, [string]$name) {
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
    $wanted = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, $name)
    for ($try = 0; $try -lt 20; $try++) {
        $button = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, $wanted) | Where-Object { -not $_.Current.IsOffscreen } | Select-Object -First 1
        if ($button) { break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $button) { throw "there is no button '$name'" }
    $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep 2
}

$missing = [System.Collections.Generic.List[string]]::new()
$steps = 'Create a new vault', 'I already use Tessera on another device', 'Restore from a backup'
foreach ($scale in '1.25', '1.5', '2') {
    $env:QT_SCALE_FACTOR = $scale
    $scaled = Start-Process $program -PassThru
    Start-Sleep 12
    Measure-Middle $scaled "scale $scale"
    try { foreach ($step in $steps) {
        Push-Button $scaled $step
        Measure-Middle $scaled "scale $scale, $step"
        Push-Button $scaled 'Back'
        Measure-Middle $scaled "scale $scale, back from $step"
    } } catch { $missing.Add("scale $scale`: $_") }
    Stop-Process -Force $scaled
    Start-Sleep 3
}
$env:QT_SCALE_FACTOR = $null

$desktop = Start-Process $program -PassThru -RedirectStandardError (Join-Path $Shots 'desktop.log')
Start-Sleep 15
if ($desktop.HasExited) { Get-Content (Join-Path $Shots 'desktop.log'); throw "Tessera Desktop ended with code $($desktop.ExitCode)" }
Save-Screen 'first-start'
Measure-Middle $desktop 'first start'
try {
    Push-Button $desktop $steps[1]
    Start-Sleep 2
    Save-Screen 'join'
    Measure-Middle $desktop 'join'
    Push-Button $desktop 'Back'
    Push-Button $desktop $steps[0]
    Save-Screen 'create'
    Push-Button $desktop 'Back'
} catch { $missing.Add("walking the setup steps: $_") }
$daemon = Get-CimInstance Win32_Process -Filter "Name = 'tesserad.exe'"
if ($daemon.ParentProcessId -ne $desktop.Id) { throw 'the daemon is not a child of Tessera Desktop' }
$tool = Join-Path $Programs 'tessera.exe'
$password = 'only for these pictures 7'
$password, $password | & $tool init
if ($LASTEXITCODE) { throw 'the command line cannot make a vault' }
foreach ($entry in @(('GitHub', 'alex', 'https://github.com'), ('Wikipedia', 'alex.example', 'https://wikipedia.org'), ('Mail', 'alex@example.com', 'https://mail.example.com'))) {
    $password | & $tool add --title $entry[0] --username $entry[1] --url $entry[2] --generate
    if ($LASTEXITCODE) { throw 'the command line cannot add an entry' }
}
Start-Process $program -ArgumentList '--quit' -Wait
$desktop = Start-Process $program -PassThru -RedirectStandardError (Join-Path $Shots 'desktop-2.log')
Start-Sleep 12
$shell = New-Object -ComObject WScript.Shell
$shell.AppActivate($desktop.Id) | Out-Null
Start-Sleep 2
Save-Screen 'locked'
Measure-Middle $desktop 'locked'
[System.Windows.Forms.SendKeys]::SendWait($password)
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 8
Save-Screen 'main'
Measure-Middle $desktop 'unlocked'
Start-Process $program -ArgumentList '--quick' -Wait
Start-Sleep 5
Save-Screen 'quick'
Stop-Process -Force $desktop
Start-Sleep 3
if (Get-Process tesserad -ErrorAction SilentlyContinue) { throw 'the daemon outlived Tessera Desktop' }
if ($packaged -ne ((Get-ChildItem $Programs -Recurse -File | Sort-Object FullName | ForEach-Object { "$($_.FullName) $($_.Length)" }) -join "`n")) { throw 'running Tessera changed its own folder, the installer would carry that' }
Get-Content (Join-Path $Shots 'desktop.log')
'started, showed the quick window, and took the daemon with it when it was killed'

$sheet = [System.Drawing.Bitmap]::new(1280, 1440)
$canvas = [System.Drawing.Graphics]::FromImage($sheet)
$canvas.InterpolationMode = 'HighQualityBicubic'
$canvas.Clear([System.Drawing.Color]::Gray)
$place = 0
foreach ($name in 'first-start', 'create', 'join', 'locked', 'main', 'quick') {
    $file = Join-Path (Resolve-Path $Shots).Path "$name-window.png"
    if (-not (Test-Path $file)) { $place++; continue }
    $shot = [System.Drawing.Image]::FromFile($file)
    $fit = [Math]::Min(1.0, [Math]::Min(630 / $shot.Width, 470 / $shot.Height))
    $canvas.DrawImage($shot, [single](640 * ($place % 2) + (640 - $fit * $shot.Width) / 2), [single](480 * [Math]::Floor($place / 2) + (480 - $fit * $shot.Height) / 2), [single]($fit * $shot.Width), [single]($fit * $shot.Height))
    $place++
}
$jpeg = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
foreach ($width in 1280, 1000, 800) {
    $picture = [System.Drawing.Bitmap]::new($sheet, $width, [int](1440 * $width / 1280))
    foreach ($quality in 80, 65, 50, 40, 30) {
        $settings = [System.Drawing.Imaging.EncoderParameters]::new(1)
        $settings.Param[0] = [System.Drawing.Imaging.EncoderParameter]::new([System.Drawing.Imaging.Encoder]::Quality, [long]$quality)
        $stream = [IO.MemoryStream]::new()
        $picture.Save($stream, $jpeg, $settings)
        if ($stream.Length -le 30000) { break }
    }
    if ($stream.Length -le 30000) { break }
}
$text = [Convert]::ToBase64String($stream.ToArray())
for ($at = 0; $at -lt $text.Length -and $at -lt 40000; $at += 4000) { "::notice title=picture $([int]($at / 4000)) of quality ${quality}::" + $text.Substring($at, [Math]::Min(4000, $text.Length - $at)) }
if ($missing.Count) { throw ($missing -join "`n") }
