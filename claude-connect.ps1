# Spine. Copyright (c) 2026 Red CodeK, part of Spine. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
# Connects Claude Code to Spine (the MCP server, the skill and the status line), or removes all three.
param([switch]$Remove)
$app = $PSScriptRoot
$marker = Join-Path $app 'connected.txt'
if ($Remove -and -not (Test-Path $marker)) { return }   # never connected: remove nothing
if (-not $Remove) { Set-Content $marker 'Claude Code' }
$skills = Join-Path $env:USERPROFILE '.claude\skills'
$targets = @{ 'spine' = 'skill\spine'; 'spine-indicator' = 'mod\spine-indicator'; 'spine-export' = 'skill\spine-export' }
$claude = (Get-Command claude -ErrorAction SilentlyContinue).Source
if (-not $claude) {                                  # the desktop app keeps its own copy, off PATH
    $claude = Get-ChildItem "$env:LOCALAPPDATA\Claude-Data\*\claude-code\*\*\claude.exe", "$env:APPDATA\Claude\claude-code\*\claude.exe" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime | Select-Object -Last 1 -ExpandProperty FullName
}
if ($claude) { & $claude mcp remove --scope user spine 2>$null | Out-Null }
foreach ($name in $targets.Keys) {
    $to = Join-Path $skills $name
    if (Test-Path $to) { Remove-Item $to -Recurse -Force }
    if (-not $Remove) {
        New-Item -ItemType Directory -Force $skills | Out-Null
        Copy-Item (Join-Path $app $targets[$name]) $to -Recurse
        if ($name -eq 'spine-indicator') { [IO.File]::WriteAllLines((Join-Path $to 'app.txt'), [string[]]@($app, (Join-Path $env:LOCALAPPDATA 'Spine'))) }
    }
}
if ($Remove) { Remove-Item $marker; 'Claude Code disconnected.'; return }
if (-not $claude) { "Skill and status line added. Claude Code's program was not found, so add the server yourself:"; "claude mcp add --scope user spine -- python `"$app\mcp_server.py`""; exit 2 }
if (-not (Get-Command python -ErrorAction SilentlyContinue)) { 'Skill and status line added. The MCP server needs Python, which was not found.'; exit 3 }
& $claude mcp add --scope user spine -- python (Join-Path $app 'mcp_server.py')
exit $LASTEXITCODE
