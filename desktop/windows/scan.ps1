param([Parameter(Mandatory)][string]$Target)

$ErrorActionPreference = 'Stop'
$scanner = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
& $scanner -SignatureUpdate
for ($attempt = 1; ; $attempt++) {
    $report = (& $scanner -Scan -ScanType 3 -File (Resolve-Path $Target).Path -DisableRemediation | Out-String).Trim()
    $code = $LASTEXITCODE
    if (-not $code) { break }
    if ($report -notmatch 'CmdTool: Failed') { throw "Defender reports a threat, code ${code}: $report" }
    if ($attempt -eq 10) { throw "Defender did not run, code ${code}: $report" }
    Start-Sleep 30
}
$report
"Defender signatures: $((Get-MpComputerStatus).AntivirusSignatureVersion)"
