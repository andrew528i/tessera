param([Parameter(Mandatory)][string]$Target)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$version = '37.1'
$hash = '45c8ba4bd45cee831504da9a1bd410e5c50e3a48bf658553de5586071e7640c0'

New-Item -ItemType Directory -Force $Target | Out-Null
$file = Join-Path $Target 'protoc.zip'
Invoke-WebRequest "https://github.com/protocolbuffers/protobuf/releases/download/v$version/protoc-$version-win64.zip" -OutFile $file -MaximumRetryCount 5 -RetryIntervalSec 10
$found = (Get-FileHash $file -Algorithm SHA256).Hash
if ($found -ne $hash) { throw "protoc has SHA256 $found" }
Expand-Archive -Force $file $Target
"PROTOC=$(Join-Path $Target 'bin/protoc.exe')" >> $env:GITHUB_ENV
