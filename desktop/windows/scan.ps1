param([Parameter(Mandatory)][string]$Target)

$ErrorActionPreference = 'Stop'
$scanner = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
& $scanner -SignatureUpdate
& $scanner -Scan -ScanType 3 -File (Resolve-Path $Target).Path -DisableRemediation
if ($LASTEXITCODE) { throw "Defender reports a threat or did not run, code $LASTEXITCODE" }
"Defender signatures: $((Get-MpComputerStatus).AntivirusSignatureVersion)"
