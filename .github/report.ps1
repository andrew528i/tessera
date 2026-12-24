param([Parameter(Mandatory)][scriptblock]$Command)

$ErrorActionPreference = 'Continue'
$PSNativeCommandUseErrorActionPreference = $false
$global:LASTEXITCODE = 0
$failed = $null
try { & $Command 2>&1 | ForEach-Object { "$_" } | Tee-Object -Variable lines | Out-Host }
catch { $failed = "$_" }
if ($failed -or $LASTEXITCODE) {
    $code = $LASTEXITCODE
    $errors = @($lines | Select-String -Pattern '^error|: error|fatal error|panicked|FAILED|failures:' -Context 0, 6 | Select-Object -First 12 | ForEach-Object { "$_" })
    $text = (@($errors) + '--- end of the output ---' + @($lines | Select-Object -Last 25) + $failed) -join "`n"
    if ($text.Length -gt 60000) { $text = $text.Substring(0, 60000) }
    "::error::" + ($text -replace '%', '%25' -replace "`r", '' -replace "`n", '%0A')
    exit [Math]::Max(1, [int]$code)
}
