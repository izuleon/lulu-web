# Copy the production database (pg_dump) and all uploaded images + logs from
# the VPS to .\backups\<timestamp>\ on this machine. Usage:
#   .\scripts\backup.ps1            # keep every backup
#   .\scripts\backup.ps1 -Keep 10   # keep only the newest 10
param([int]$Keep = 0)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
if ($Keep -gt 0) { cargo xtask backup --keep $Keep } else { cargo xtask backup }
exit $LASTEXITCODE
