$log = Join-Path ([IO.Path]::GetTempPath()) 'report.log'
if (Test-Path $log) {
    $lines = @(Get-Content $log)
    $told = @($lines | Select-String 'has been running for over' | ForEach-Object Line) + '...' + @($lines | Select-Object -Last 25)
    "::error::The step before never ended:%0A" + (($told -join "`n").Substring(0, [Math]::Min(3800, ($told -join "`n").Length)) -replace '%', '%25' -replace "`r", '' -replace "`n", '%0A')
    Remove-Item $log
}
