# Installs a Vox2MIDI installer on this machine and checks what people will get.
# usage: check-windows-install.ps1 <setup.exe>
param([string]$Setup)
$ErrorActionPreference = "Stop"

Add-Type @"
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class Midi {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct Caps { public ushort Mid, Pid; public uint Version; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name; public uint Support; }
  [DllImport("winmm.dll")] static extern uint midiInGetNumDevs();
  [DllImport("winmm.dll", CharSet = CharSet.Unicode)] static extern uint midiInGetDevCapsW(System.UIntPtr id, out Caps caps, uint size);
  public static string[] Inputs() {
    var names = new List<string>();
    for (uint i = 0; i < midiInGetNumDevs(); i++) { Caps c; if (midiInGetDevCapsW((System.UIntPtr)i, out c, (uint)Marshal.SizeOf(typeof(Caps))) == 0) names.Add(c.Name); }
    return names.ToArray();
  }
}
"@
# Some apps list ports through the newer Windows Runtime API, with names of its own.
function RuntimeInputs {
  powershell.exe -NoProfile -Command {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $null = [Windows.Devices.Midi.MidiInPort, Windows.Devices.Midi, ContentType=WindowsRuntime]
    $null = [Windows.Devices.Enumeration.DeviceInformation, Windows.Devices.Enumeration, ContentType=WindowsRuntime]
    $search = [Windows.Devices.Enumeration.DeviceInformation]::FindAllAsync([Windows.Devices.Midi.MidiInPort]::GetDeviceSelector())
    $wait = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }
    $task = $wait.MakeGenericMethod([Windows.Devices.Enumeration.DeviceInformationCollection]).Invoke($null, @($search))
    $null = $task.Wait(10000)
    ($task.Result | ForEach-Object Name) -join ", "
  }
}
function Inputs { @([Midi]::Inputs()) }

Start-Process $Setup -ArgumentList "/S" -Wait
$folder = Join-Path $env:LOCALAPPDATA "Vox2MIDI"
Get-ChildItem $folder | Format-Table Name, Length
$build = [Environment]::OSVersion.Version.Build
$api = Test-Path "$folder/Windows.Devices.Midi2.dll"
Write-Output "Windows build $build, Microsoft's preview installed: $api"
if ($api -ne ($build -ge 26200)) { throw "The preview belongs on Windows 11 25H2 or newer, and only there." }
if (-not $api) { exit 0 }

$app = Get-ChildItem $folder -Filter *.exe | Where-Object Name -ne "uninstall.exe" | Select-Object -First 1
foreach ($run in 1, 2) {
  $process = Start-Process $app.FullName -PassThru
  $deadline = (Get-Date).AddSeconds(40)
  while ((Inputs) -notcontains "Vox2MIDI" -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
  Start-Sleep 3
  $ports = Inputs
  Write-Output "Run ${run}, app open: $($ports -join ', ')"
  Write-Output "Run ${run}, Windows Runtime ports: $(RuntimeInputs)"
  if (@($ports -eq "Vox2MIDI").Count -ne 1) { throw "Live should see exactly one Vox2MIDI port." }
  if ($process.HasExited) { throw "The app closed by itself." }
  Stop-Process $process
  Start-Sleep 2
  Write-Output "Run ${run}, app closed: $((Inputs) -join ', ')"
}
