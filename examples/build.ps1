# Spine. Copyright (c) 2026 Red CodeK, part of Spine. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
# A build script that tells Spine where it is:  .\build.ps1 > build.log 2> build.err
# A failed cmdlet stops the build, or its step would count as done.  Native stderr is left alone.
$PSDefaultParameterValues['*:ErrorAction'] = 'Stop'
function Step($name, [scriptblock]$work) {
    # check.py resume lists the finished steps here, so they are not done again.
    if (($env:SPINE_DONE -split ';') -contains $name) { "skipped, already done: $name"; return }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    & $work
    if ($LASTEXITCODE) { exit $LASTEXITCODE }     # the time line below means "this step succeeded"
    "[time] ${name}: {0}:{1:00}" -f [int][math]::Floor($clock.Elapsed.TotalMinutes), $clock.Elapsed.Seconds
}
"=== Building ==="
Step 'compile' { Start-Sleep 5 }
Step 'tests'   { Start-Sleep 8 }
Step 'package' { Start-Sleep 3 }
"Done: build finished"
