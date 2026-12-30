# Downloads Microsoft's preview MIDI API, which lets Vox2MIDI create its own port on Windows.
# usage: get-windows-midi.ps1 <x64|arm64> <folder>
# Shipping these files accepts the terms in the release notes:
# https://github.com/microsoft/MIDI/releases/tag/inbox-preview-11
param([string]$Architecture, [string]$Folder)
$ErrorActionPreference = "Stop"
$url = "https://github.com/microsoft/MIDI/releases/download/inbox-preview-11/Windows.Devices.Midi2.0.99.92-preview.11.nupkg"
$work = Join-Path ([IO.Path]::GetTempPath()) "vox2midi-windows-midi"
New-Item -ItemType Directory -Force $work, $Folder | Out-Null
Invoke-WebRequest $url -OutFile "$work/api.zip"
$expected = "13AFC6E6DA2ADAC309AB8C174352F46F1C0EBE2D79E65475BD6274DEFB73DF74"
if ((Get-FileHash "$work/api.zip" -Algorithm SHA256).Hash -ne $expected) { throw "The download isn't the version Vox2MIDI was tested with." }
Expand-Archive "$work/api.zip" "$work/api" -Force
Copy-Item "$work/api/runtimes/win-$Architecture/native/*" $Folder -Include *.dll, *.pri
Get-ChildItem $Folder
