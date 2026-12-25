# List images on the VPS that no content and no saved revision uses, ask for
# confirmation, then delete them (files, WebP variants and DB rows).
# Usage:  .\scripts\cleanup-images.ps1        # asks before deleting
#         .\scripts\cleanup-images.ps1 -Yes   # no question (for automation)
param([switch]$Yes)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
if ($Yes) { cargo xtask cleanup-images --yes } else { cargo xtask cleanup-images }
exit $LASTEXITCODE
