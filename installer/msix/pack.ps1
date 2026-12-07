# Packs the built browser (target/release-bundle/Perseus) as Perseus-<version>-windows-x64.msix for the Microsoft
# Store. The identity is Partner Center's: Product management > Product identity.
#   pwsh installer/msix/pack.ps1 -Version 0.1.23 -IdentityName 12345Perseus.Perseus -Publisher "CN=…" -PublisherDisplayName Perseus
param(
  [Parameter(Mandatory)][string]$Version,
  [Parameter(Mandatory)][string]$IdentityName,
  [Parameter(Mandatory)][string]$Publisher,
  [Parameter(Mandatory)][string]$PublisherDisplayName
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot/../.."
$stage = Join-Path ([IO.Path]::GetTempPath()) "perseus-msix"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
Copy-Item -Recurse "$root/target/release-bundle/Perseus" $stage
Copy-Item -Recurse "$PSScriptRoot/Assets" "$stage/Assets"
$esc = { param($s) [Security.SecurityElement]::Escape($s) }
(Get-Content -Raw "$PSScriptRoot/AppxManifest.xml") `
  -replace '\$Version\$', $Version -replace '\$IdentityName\$', (& $esc $IdentityName) `
  -replace '\$Publisher\$', (& $esc $Publisher) -replace '\$PublisherDisplayName\$', (& $esc $PublisherDisplayName) |
  Set-Content -Encoding utf8 "$stage/AppxManifest.xml"
# The newest Windows SDK's.
$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" | Sort-Object FullName | Select-Object -Last 1
$out = Join-Path $root "Perseus-$Version-windows-x64.msix"
& $makeappx.FullName pack /d $stage /p $out /o
if ($LASTEXITCODE) { throw "makeappx failed" }
Write-Output $out
