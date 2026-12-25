# Deploy the latest pushed `master` to the VPS (settings: vps.config.yaml).
# Builds on the server while the current site keeps running, then
# stop -> migrate -> start -> health check. Refuses if local master has
# unpushed commits. Usage:  .\scripts\deploy.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
cargo xtask deploy --branch hoopoepictures
exit $LASTEXITCODE
