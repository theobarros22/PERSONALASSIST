# Copyright (c) 2026 Freefall contributors
# SPDX-License-Identifier: MIT
# Interactive manual test only. Run on a desktop that can be given to the test.
param(
    [Parameter(Mandatory=$true)][string]$Python,
    [Parameter(Mandatory=$true)][string]$Client
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$dir = Join-Path ([IO.Path]::GetTempPath()) ('freefall-confirm-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
$file = Join-Path $dir 'disposable.txt'
[IO.File]::WriteAllText($file, '')
$stdout = Join-Path $dir 'brain.out'
$stderr = Join-Path $dir 'brain.err'
$oldPythonPath = $env:PYTHONPATH
$env:PYTHONPATH = Join-Path $root 'src'
try {
    Write-Host 'Close other Notepad instances before continuing. The test opens a disposable file.'
    Read-Host 'Press Enter to open Notepad'
    $note = Start-Process notepad.exe -ArgumentList ('"' + $file + '"') -PassThru
    Write-Host "Focus the empty document in Notepad. Test file: $file"
    Read-Host 'Press Enter once it is ready'
    # stdin must remain open: the fake brain stops when stdin closes.
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $Python
    $info.WorkingDirectory = $root
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.ArgumentList.Add((Join-Path $root 'clients/scripts/fake_brain.py'))
    $info.ArgumentList.Add('--data-dir')
    $info.ArgumentList.Add($dir)
    $info.ArgumentList.Add('--confirm-notepad')
    $brain = [Diagnostics.Process]::Start($info)
    $line = $brain.StandardOutput.ReadLine()
    if ($line -notmatch '^PORT (\d+)$') { throw "Brain failed: $line" }
    $url = "ws://127.0.0.1:$($Matches[1])/v1/session"
    Write-Host 'Choose Approve, Deny, wait for timeout, or press Esc twice while the card is visible.'
    & $Client --brain $url --private notepad --mode background --text 'run the confirmation fixture' --seconds 30
    Write-Host 'Inspect the Notepad document; do not save it. Close it without saving.'
    Read-Host 'Press Enter after inspection'
} finally {
    if ($brain) { $brain.StandardInput.Close(); if (-not $brain.WaitForExit(3000)) { $brain.Kill() }; $brain.Dispose() }
    $env:PYTHONPATH = $oldPythonPath
    Write-Host "Disposable files remain at $dir; delete them after closing Notepad."
}
