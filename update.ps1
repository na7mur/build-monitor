# Spine. Copyright (c) 2026 Red CodeK, part of Spine. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
# Looks at the published releases and, when there is a newer one, downloads its installer and runs it quietly.
# The download must match the SHA-256 GitHub publishes for it.  Nothing about this PC is sent.
#   update.ps1 -Current 0.4.0              check and update (unless "auto_update": false in config.json)
#   update.ps1 -Current 0.4.0 -CheckOnly   only say what it would do
param([Parameter(Mandatory)][string]$Current, [switch]$CheckOnly, [switch]$Manual)
$ErrorActionPreference = 'Stop'
$repo = 'na7mur/spine'
$data = if ($env:SPINE_DATA) { $env:SPINE_DATA } else { Join-Path $env:LOCALAPPDATA 'Spine' }
function Say($text) {
    $text
    New-Item -ItemType Directory -Force $data | Out-Null
    Set-Content (Join-Path $data 'update.log') "$(Get-Date -Format 's') $text" -Encoding utf8
}
try {
    $config = Join-Path $data 'config.json'
    if (-not $Manual -and (Test-Path $config) -and (Get-Content $config -Raw | ConvertFrom-Json).auto_update -eq $false) { return }
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest" -Headers @{ 'User-Agent' = 'Spine' } -TimeoutSec 30
    $latest = [version]($release.tag_name.TrimStart('v'))
    if ($latest -le [version]$Current) { Say "Up to date. You have $Current, the latest published is $latest."; return }
    $asset = $release.assets | Where-Object name -eq 'Spine-Setup.exe' | Select-Object -First 1
    if (-not $asset -or $asset.digest -notmatch '^sha256:[0-9a-f]{64}$' -or
        -not $asset.browser_download_url.StartsWith('https://github.com/na7mur/')) {
        Say "Version $latest has no verifiable installer; not updating."; return
    }
    # Only saying so: nothing is downloaded until the user agrees.
    if ($CheckOnly) { Say "Version $latest is available."; return }
    $file = Join-Path $data "update\Spine-Setup-$latest.exe"
    New-Item -ItemType Directory -Force (Split-Path $file) | Out-Null
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest $asset.browser_download_url -OutFile $file -UseBasicParsing -TimeoutSec 300
    # Not Get-FileHash: started from a PowerShell 7 window, Windows PowerShell cannot find that command.
    $stream = [IO.File]::OpenRead($file)
    try { $hash = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($stream)).Replace('-', '') }
    finally { $stream.Dispose() }
    if ($hash -ne $asset.digest.Substring(7)) {
        Remove-Item $file
        Say "The download of $latest did not match its published hash; not installed."; return
    }
    # Only ever run Spine's installer: never an uninstaller or anything else, whatever the download is called.
    $info = (Get-Item $file).VersionInfo
    if ($info.ProductName.Trim() -ne 'Spine' -or $info.FileDescription.Trim() -notin 'Spine Setup', 'Spine') {
        Remove-Item $file
        Say "The download of $latest is not Spine's installer; not run."; return
    }
    Say "Updating $Current to $latest."
    Start-Process $file -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-'
} catch {
    Say "Could not check for updates: $($_.Exception.Message)"
}
