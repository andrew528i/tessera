param([Parameter(Mandatory)][scriptblock]$Command, [int]$Tests = 0)

$ErrorActionPreference = 'Continue'
$PSNativeCommandUseErrorActionPreference = $false
$global:LASTEXITCODE = 0
$failed = $null
$log = Join-Path ([IO.Path]::GetTempPath()) 'report.log'
Set-Content $log ''
try { & $Command 2>&1 | ForEach-Object { "$_"; Add-Content $log "$_" } | Tee-Object -Variable lines | Out-Host }
catch { $failed = "$_" }
Remove-Item $log
$passed = 0
foreach ($line in @($lines)) { if ($line -match '(?:^test result: ok\. |^Totals: )(\d+) passed') { $passed += [int]$Matches[1] } }
if (-not $failed -and -not $LASTEXITCODE -and $passed -lt $Tests) { $failed = "only $passed tests ran, at least $Tests were expected" }
if ($failed -or $LASTEXITCODE) {
    $code = $LASTEXITCODE
    $lines = @($lines)
    $told = [System.Collections.Generic.List[string]]::new()
    $left = 0
    foreach ($line in $lines) {
        if ($line -match '^(QWARN|QDEBUG|PASS|SKIP) ') { continue }
        if ($line -match '^---- .* stdout ----$') { $left = 9 }
        elseif ($line -match "^thread '.*panicked at ") { $left = [Math]::Max($left, 4) }
        elseif ($line -match '^FAIL! ') { $left = 5 }
        elseif ($line -match '^(error(\[|:)|fatal error)|: (fatal )?error |LINK : ') { $left = 7 }
        elseif ($line -match '^test result: FAILED|^Totals: .* [1-9][0-9]* failed') { $left = 1 }
        if ($left -gt 0 -and $line.Trim()) { $told.Add($line); $left-- }
    }
    if (-not $told.Count) { $told.AddRange([string[]]@($lines | Select-Object -Last 30)) }
    if ($failed) { $told.Add($failed) }
    $part = ''
    $parts = [System.Collections.Generic.List[string]]::new()
    foreach ($line in $told) {
        $line = $line.Substring(0, [Math]::Min($line.Length, 1000))
        if ($part.Length + $line.Length -gt 3800) { $parts.Add($part); $part = '' }
        $part += "$line`n"
    }
    $parts.Add($part)
    foreach ($part in $parts | Select-Object -First 9) { "::error::" + ($part -replace '%', '%25' -replace "`r", '' -replace "`n", '%0A') }
    exit [Math]::Max(1, [int]$code)
}
