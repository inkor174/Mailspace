param([Parameter(Mandatory = $true)][string]$InputPath)
$ErrorActionPreference = 'Stop'
$client = Get-Content -LiteralPath $InputPath -Raw | ConvertFrom-Json
if (-not $client.installed -or $client.web) { throw 'Expected a Google OAuth Desktop app JSON with an installed section.' }
$id = [string]$client.installed.client_id
if ($id -notmatch '^[A-Za-z0-9._-]+\.apps\.googleusercontent\.com$') { throw 'Invalid Google Desktop OAuth Client ID.' }
$output = Join-Path $PSScriptRoot '..\src-tauri\google-client-id.txt'
[System.IO.File]::WriteAllText([System.IO.Path]::GetFullPath($output), $id + "`n", [System.Text.UTF8Encoding]::new($false))
Write-Host 'Desktop OAuth Client ID configured. The JSON client secret was not copied.'
