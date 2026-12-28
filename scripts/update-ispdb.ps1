param([Parameter(Mandatory=$true)][string]$SourceDirectory)
$ErrorActionPreference = 'Stop'
$source = (Resolve-Path -LiteralPath $SourceDirectory).Path
$files = Get-ChildItem -LiteralPath (Join-Path $source 'ispdb') -Filter '*.xml' -File
$settings = [System.Xml.XmlReaderSettings]::new()
$settings.DtdProcessing = [System.Xml.DtdProcessing]::Prohibit
$settings.XmlResolver = $null
function NodeText($element, [string]$xpath) {
    $node = $element.SelectSingleNode($xpath)
    if ($null -eq $node) { return '' }
    return $node.InnerText.Trim()
}
$providers = [System.Collections.Generic.List[object]]::new()
foreach ($file in $files) {
    $stream = [System.IO.File]::OpenRead($file.FullName)
    try {
        $reader = [System.Xml.XmlReader]::Create($stream, $settings)
        try {
            $document = [System.Xml.XmlDocument]::new()
            $document.XmlResolver = $null
            $document.Load($reader)
        } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
    foreach ($provider in $document.SelectNodes('/clientConfig/emailProvider')) {
        $domains = @($provider.SelectNodes('domain') | ForEach-Object { $_.InnerText.Trim().ToLowerInvariant() } | Where-Object { $_ -match '^[a-z0-9-]+(\.[a-z0-9-]+)+$' } | Sort-Object -Unique)
        $servers = @($provider.SelectNodes('incomingServer[@type="imap"]') | ForEach-Object {
            $hostname = (NodeText $_ 'hostname').ToLowerInvariant()
            $portText = NodeText $_ 'port'
            $socketType = (NodeText $_ 'socketType').ToUpperInvariant()
            $username = NodeText $_ 'username'
            $auth = @($_.SelectNodes('authentication') | ForEach-Object { $_.InnerText.Trim().ToLowerInvariant() })
            $port = 0
            if ([int]::TryParse($portText, [ref]$port) -and $port -gt 0 -and $port -lt 65536 -and $socketType -in @('SSL','STARTTLS')) {
                @{ host = $hostname; port = $port; encryption = $(if ($socketType -eq 'SSL') { 'tls' } else { 'starttls' }); username = $username; authentication = $auth }
            }
        })
        if ($domains.Count -and $servers.Count) {
            $name = NodeText $provider 'displayShortName'
            if (-not $name) { $name = NodeText $provider 'displayName' }
            if (-not $name) { $name = $domains[0] }
            $providers.Add(@{ name = $name; domains = $domains; servers = $servers; sourceFile = $file.Name })
        }
    }
}
$revision = (git -C $source rev-parse HEAD).Trim()
$updatedAt = (git -C $source log -1 --format=%cI).Trim()
$domainCount = @($providers | ForEach-Object { $_.domains } | Sort-Object -Unique).Count
$snapshot = @{ version = $revision; updatedAt = $updatedAt; providerCount = $providers.Count; domainCount = $domainCount; providers = @($providers) }
$destination = Join-Path $PSScriptRoot '..\src\lib\ispdb-snapshot.json'
$json = ConvertTo-Json -InputObject $snapshot -Depth 10 -Compress
[System.IO.File]::WriteAllText($destination, $json, [System.Text.UTF8Encoding]::new($false))
Write-Output "ISPDB snapshot: $($providers.Count) providers, $domainCount domains, revision $revision"
