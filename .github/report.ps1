param([Parameter(Mandatory)][scriptblock]$Command, [int]$Tests = 0)

$ErrorActionPreference = 'Continue'
$PSNativeCommandUseErrorActionPreference = $false
$global:LASTEXITCODE = 0
$failed = $null
try { & $Command 2>&1 | ForEach-Object { "$_" } | Tee-Object -Variable lines | Out-Host }
catch { $failed = "$_" }
$passed = 0
foreach ($line in @($lines)) { if ($line -match '(?:^test result: ok\. |^Totals: )(\d+) passed') { $passed += [int]$Matches[1] } }
if (-not $failed -and -not $LASTEXITCODE -and $passed -lt $Tests) { $failed = "only $passed tests ran, at least $Tests were expected" }
if ($failed -or $LASTEXITCODE) {
    $code = $LASTEXITCODE
    $lines = @($lines)
    $told = [System.Collections.Generic.List[string]]::new()
    $left = 0
    foreach ($line in $lines) {
        if ($line -match '^---- .* stdout ----$') { $left = 9 }
        elseif ($line -match '^FAIL! ') { $left = 5 }
        elseif ($line -match '^(error(\[|:)|fatal error)|: (fatal )?error |LINK : ') { $left = 7 }
        elseif ($line -match '^test result: FAILED|^Totals: .* [1-9][0-9]* failed') { $left = 1 }
        if ($left -gt 0 -and $line.Trim()) { $told.Add($line); $left-- }
    }
    if (-not $told.Count) { $told.AddRange([string[]]@($lines | Select-Object -Last 30)) }
    if ($failed) { $told.Add($failed) }
    $text = $told -join "`n"
    if ($text.Length -gt 60000) { $text = $text.Substring(0, 60000) }
    "::error::" + ($text -replace '%', '%25' -replace "`r", '' -replace "`n", '%0A')
    exit [Math]::Max(1, [int]$code)
}
