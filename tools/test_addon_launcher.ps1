[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('amp-addon-launch-'+[Guid]::NewGuid().ToString('N'))
$profile=Join-Path $root 'profile'
New-Item -ItemType Directory -Path $profile -Force|Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'launch-windows-installed.ps1') -Destination $root
@{schema=1;role='Desktop';profile=$profile;music=(Join-Path $root 'music')}|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $root 'installed-launch.json') -Encoding UTF8
$source=Join-Path $root 'fixture.cs'
@'
using System;
using System.IO;
class Fixture {
 static void Main() {
  File.WriteAllText(Environment.GetEnvironmentVariable("AMP_LAUNCH_FIXTURE_OUTPUT"), Environment.GetEnvironmentVariable("AMP_ENGINE_EXE") ?? "");
 }
}
'@|Set-Content -LiteralPath $source -Encoding UTF8
$exe=Join-Path $root 'amp-player.exe'
& (Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe') /nologo /target:exe "/out:$exe" $source
if($LASTEXITCODE){throw 'Launcher fixture compilation failed'}
$priorEngine=$env:AMP_ENGINE_EXE
$priorOutput=$env:AMP_LAUNCH_FIXTURE_OUTPUT
try{
 foreach($kind in @('legacy-default','explicit-custom')){
  $output=Join-Path $root ($kind+'.txt')
  $env:AMP_LAUNCH_FIXTURE_OUTPUT=$output
  $env:AMP_ENGINE_EXE=if($kind -eq 'legacy-default'){Join-Path $root 'addons\amp-engine.exe'}else{Join-Path $root 'custom-engine.exe'}
  & (Join-Path $root 'launch-windows-installed.ps1')
  $deadline=[DateTime]::UtcNow.AddSeconds(5)
  while(!(Test-Path -LiteralPath $output) -and [DateTime]::UtcNow -lt $deadline){Start-Sleep -Milliseconds 50}
  if(!(Test-Path -LiteralPath $output)){throw "Child environment not captured: $kind"}
  foreach($p in [Diagnostics.Process]::GetProcessesByName('amp-player')){if($p.MainModule.FileName -eq $exe){if(!$p.WaitForExit(5000)){throw 'Fixture process did not exit'}}}
  $actual=[IO.File]::ReadAllText($output)
  if($kind -eq 'legacy-default' -and $actual -ne ''){throw 'Generated engine override still masks user add-ons'}
  if($kind -eq 'explicit-custom' -and $actual -ne $env:AMP_ENGINE_EXE){throw 'Explicit engine override was lost'}
 }
 Write-Output 'Installed launcher retires its generated engine default and preserves explicit overrides'
}finally{$env:AMP_ENGINE_EXE=$priorEngine;$env:AMP_LAUNCH_FIXTURE_OUTPUT=$priorOutput}
