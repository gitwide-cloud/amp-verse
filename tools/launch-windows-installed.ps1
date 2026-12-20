[CmdletBinding()]
param([ValidateSet('Window','Tray','Console','Background','Integrate','Firewall')][string]$Mode='Window')
$ErrorActionPreference='Stop'
$installRoot=$PSScriptRoot
$l=Get-Content -LiteralPath (Join-Path $installRoot 'installed-launch.json') -Raw -Encoding UTF8|ConvertFrom-Json
if($l.schema -ne  1 -or $l.role -notin  @('Desktop','Server')){throw 'Installed launch configuration is unavailable.'}
function Quote([string]$value){'"'+[regex]::Replace($value,'(\\+)$','$1$1')+'"'}
function Child([string]$exe,[string]$arguments,[bool]$hidden){
 $info=New-Object Diagnostics.ProcessStartInfo
 $info.FileName=$exe;$info.Arguments=$arguments;$info.WorkingDirectory=$installRoot
 $info.UseShellExecute=$false;$info.CreateNoWindow=$hidden
 $info.EnvironmentVariables['PATH']=$installRoot+';'+$env:PATH
 # Tells the server it was started here, so it doesn't open a second tray.
 $info.EnvironmentVariables['AMP_VERSE_LAUNCHER']='1'
 return $info
}
$stateRoot=[IO.Path]::GetFullPath([string]$l.profile)
if(!(Test-Path -LiteralPath $stateRoot -PathType Container)){throw 'Private installation profile is missing. Do not create a replacement identity.'}
# A server installed the old way keeps its device identity where it already is.
$deviceRoot=if($l.device){[IO.Path]::GetFullPath([string]$l.device)}else{Join-Path $stateRoot 'device'}
# A server adopting this layout hands over its password once. Save it with
# Windows' per-user protection, then drop it before anything else starts.
if($env:AMP_ADOPT_PASSWORD){
 try{
  $saved=Join-Path $stateRoot 'lan-control.dpapi'
  if(!(Test-Path -LiteralPath $saved)){
   Import-Module (Join-Path $PSHOME 'Modules\Microsoft.PowerShell.Security\Microsoft.PowerShell.Security.psd1') -ErrorAction Stop
   $secure=ConvertTo-SecureString $env:AMP_ADOPT_PASSWORD -AsPlainText -Force
   try{$secure|ConvertFrom-SecureString|Set-Content -LiteralPath $saved -Encoding ASCII}finally{$secure.Dispose()}
  }
 }finally{Remove-Item Env:AMP_ADOPT_PASSWORD -ErrorAction SilentlyContinue}
}
# The server's place in Windows: Start menu and desktop shortcuts (made once;
# ones the person deletes stay deleted) and the per-user sign-in entry that
# starts this server with its tray icon. The choice is kept in
# windows-integration.json, which the tray's Start with Windows item also sets.
# Existing installations get this on their first launch after updating.
function Integrate{
 if($l.role -ne 'Server' -or $l.fixture){return}
 $prefPath=Join-Path $stateRoot 'windows-integration.json'
 $pref=$null
 if(Test-Path -LiteralPath $prefPath){try{$pref=Get-Content -LiteralPath $prefPath -Raw -Encoding UTF8|ConvertFrom-Json}catch{$pref=$null}}
 $start=$true;$created=$false;$declined=$false
 if($pref -and $pref.schema -eq 1){
  if($null -ne $pref.start_with_windows){$start=[bool]$pref.start_with_windows}
  if($null -ne $pref.shortcuts_created){$created=[bool]$pref.shortcuts_created}
  if($null -ne $pref.lan_access_declined){$declined=[bool]$pref.lan_access_declined}
 }
 $ps=Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
 $launcher=Join-Path $installRoot 'launch-windows-installed.ps1'
 $icon=Join-Path $installRoot 'manager\amp-server-manager.exe'
 if(!$created){
  $shell=New-Object -ComObject WScript.Shell
  foreach($folder in @([Environment]::GetFolderPath('Programs'),[Environment]::GetFolderPath('Desktop'))){
   if(!$folder -or !(Test-Path -LiteralPath $folder -PathType Container)){continue}
   $link=$shell.CreateShortcut((Join-Path $folder 'AMP Verse Server.lnk'))
   $link.TargetPath=$ps
   $link.Arguments='-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "'+$launcher+'" -Mode Window'
   $link.WorkingDirectory=$installRoot
   $link.Description='Open AMP Verse Server. Closing the window keeps the server playing.'
   if(Test-Path -LiteralPath $icon -PathType Leaf){$link.IconLocation=$icon+',0'}
   $link.Save()
  }
  # Shortcuts an older installation made still point at its old scripts.
  # Point them at this launcher too, once.
  foreach($folder in @([Environment]::GetFolderPath('Programs'),[Environment]::GetFolderPath('Desktop'),[Environment]::GetFolderPath('Startup'))){
   if(!$folder -or !(Test-Path -LiteralPath $folder -PathType Container)){continue}
   foreach($file in @(Get-ChildItem -LiteralPath $folder -Filter '*.lnk' -File -ErrorAction SilentlyContinue)){
    if($file.Name -eq 'AMP Verse Server.lnk'){continue}
    try{$old=$shell.CreateShortcut($file.FullName)}catch{continue}
    $points=([string]$old.TargetPath+' '+[string]$old.Arguments+' '+[string]$old.WorkingDirectory)
    if($points.IndexOf($installRoot,[StringComparison]::OrdinalIgnoreCase) -lt 0){continue}
    # Sign-in is the Run entry's job now; an old Startup shortcut would start a second copy.
    if($folder -eq [Environment]::GetFolderPath('Startup')){Remove-Item -LiteralPath $file.FullName -ErrorAction SilentlyContinue;continue}
    $old.TargetPath=$ps
    $old.Arguments='-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "'+$launcher+'" -Mode Window'
    $old.WorkingDirectory=$installRoot
    if(Test-Path -LiteralPath $icon -PathType Leaf){$old.IconLocation=$icon+',0'}
    $old.Save()
   }
  }
  $created=$true
 }
 $run='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
 if($start){
  if(!(Test-Path -LiteralPath $run)){New-Item -Path $run|Out-Null}
  $command='"'+$ps+'" -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "'+$launcher+'" -Mode Tray'
  Set-ItemProperty -LiteralPath $run -Name 'AMP Verse Server' -Value $command
 }else{Remove-ItemProperty -LiteralPath $run -Name 'AMP Verse Server' -ErrorAction SilentlyContinue}
 $value=if($pref -and $pref.schema -eq 1){$pref}else{[pscustomobject]@{schema=1}}
 $value|Add-Member -Force -NotePropertyName start_with_windows -NotePropertyValue $start
 # Full LAN access for the whole server. The rules outlive updates (same
 # folder, same ports), so Windows asks for approval only when they are
 # missing: normally once, at install. Declining is remembered. A server bound
 # to this computer only doesn't need them.
 if(!$declined -and !(HasLanAccess) -and ([string]$l.bind) -notmatch '^(127\.|\[::1\]|localhost)'){
  $admin=([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
  if($admin){Firewall}else{
   try{Start-Process -FilePath $ps -Verb RunAs -WindowStyle Hidden -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-WindowStyle','Hidden','-File',('"'+$launcher+'"'),'-Mode','Firewall')}
   catch{$declined=$true;Write-Warning 'Local network access was not approved; other devices may not reach this server.'}
  }
 }
 $value|Add-Member -Force -NotePropertyName shortcuts_created -NotePropertyValue $created
 $value|Add-Member -Force -NotePropertyName lan_access_declined -NotePropertyValue $declined
 [IO.File]::WriteAllText($prefPath,($value|ConvertTo-Json -Depth 4),(New-Object Text.UTF8Encoding($false)))
}
# Let every device on the local network reach the whole server: web UI,
# Library, sync, streams, pairing, casting and discovery. From the local subnet
# only, on any network profile. Two kinds of rule, all in the "AMP Verse"
# group: one per AMP Verse program in this folder (any port it opens), and one
# per server port whatever program holds it, so an update never needs new rules.
function LanRules{
 $port=[int](([string]$l.bind) -replace '^.*:','')
 $rules=@(
  @{Name='AMPVerse-Server-Port-TCP';DisplayName='AMP Verse Server (web, Library, streams)';Protocol='TCP';LocalPort=[string]$port},
  @{Name='AMPVerse-Server-Discovery-UDP';DisplayName='AMP Verse Server (discovery)';Protocol='UDP';LocalPort='18787'}
 )
 foreach($exe in @(Get-ChildItem -LiteralPath $installRoot -Filter 'amp-*.exe' -File -ErrorAction SilentlyContinue)+@(Get-Item -LiteralPath (Join-Path $installRoot 'manager\amp-server-manager.exe') -ErrorAction SilentlyContinue)){
  $name=[IO.Path]::GetFileNameWithoutExtension($exe.Name)
  foreach($protocol in 'TCP','UDP'){
   $rules+=@{Name=('AMPVerse-'+$name+'-'+$protocol);DisplayName=('AMP Verse '+$name+' (local network, '+$protocol+')');Protocol=$protocol;Program=$exe.FullName}
  }
 }
 return $rules
}
function HasLanAccess{
 # The server's own rules. A helper program added by a later update doesn't
 # listen, so it never makes Windows ask again.
 foreach($name in 'AMPVerse-Server-Port-TCP','AMPVerse-Server-Discovery-UDP','AMPVerse-amp-cast-TCP','AMPVerse-amp-cast-UDP'){
  if(!(Get-NetFirewallRule -Name $name -ErrorAction SilentlyContinue)){return $false}
 }
 return $true
}
function Firewall{
 foreach($rule in LanRules){
  $scope=@{Direction='Inbound';Action='Allow';Enabled='True';Profile='Any';RemoteAddress='LocalSubnet';Protocol=$rule.Protocol}
  if($rule.Program){$scope.Program=$rule.Program}
  if($rule.LocalPort){$scope.LocalPort=$rule.LocalPort}
  if(Get-NetFirewallRule -Name $rule.Name -ErrorAction SilentlyContinue){Set-NetFirewallRule -Name $rule.Name @scope}
  else{New-NetFirewallRule -Name $rule.Name -DisplayName $rule.DisplayName -Group 'AMP Verse' @scope|Out-Null}
 }
 # Rules from earlier builds, replaced by the ones above.
 foreach($old in 'AMPVerse-Server-TCP','AMPVerse-Server-UDP'){Remove-NetFirewallRule -Name $old -ErrorAction SilentlyContinue}
}
if($Mode -eq 'Firewall'){
 if($l.role -ne 'Server' -or $l.fixture){return}
 Firewall
 return
}
# Never let shortcut or sign-in setup stop the server from starting.
try{Integrate}catch{Write-Warning ('Windows shortcuts and startup were not updated: '+$_.Exception.Message)}
if($Mode -eq 'Integrate'){return}
if($l.role -eq 'Desktop'){
 $exe=Join-Path $installRoot 'amp-player.exe'
 $running=@(Get-CimInstance Win32_Process -Filter "Name='amp-player.exe'"|Where-Object{$_.ExecutablePath -eq $exe})
 if($running.Count){Write-Output 'AMP Verse Desktop is already running.';return}
 $info=Child $exe (Quote $l.music) $true
 $info.EnvironmentVariables['AMP_V1_MODE']='1'
 $info.EnvironmentVariables['AMP_VERSE_CONFIG_DIR']=Join-Path $stateRoot 'settings'
 $info.EnvironmentVariables['APPDATA']=Join-Path $stateRoot 'AppData'
 $info.EnvironmentVariables['AMP_DOCUMENTS_DIR']=Join-Path $stateRoot 'Documents'
 $info.EnvironmentVariables['AMP_DEVICE_CONFIG_DIR']=Join-Path $stateRoot 'device'
 # An inherited generated default must not hide a user-installed engine update.
 # Explicit overrides pointing elsewhere remain authoritative.
 if($info.EnvironmentVariables['AMP_ENGINE_EXE'] -eq (Join-Path $installRoot 'addons\amp-engine.exe')){$info.EnvironmentVariables.Remove('AMP_ENGINE_EXE')}
 $info.EnvironmentVariables.Remove('AMP_CAST_PASSWORD')
 [void][Diagnostics.Process]::Start($info)
 return
}
$exe=Join-Path $installRoot 'amp-cast.exe'
# The launcher owns this gate; it never takes ServerController's separate start mutex.
$gate=New-Object Threading.Mutex($false,('Local\AMPVerseServerLauncher-'+$(if($l.fixture){[IO.Path]::GetFileName((Split-Path $installRoot -Parent))}else{'Canonical'})))
$held=$false
try{
 try{$held=$gate.WaitOne(5000)}catch [Threading.AbandonedMutexException]{$held=$true}
 if(!$held){throw 'Another server start is in progress.'}
 $all=@(Get-CimInstance Win32_Process -Filter "Name='amp-cast.exe'")
 $same=@($all|Where-Object{$_.ExecutablePath -eq $exe})
 if(!$l.fixture -and $all.Count -and $same.Count -ne  1){throw 'Another server installation is running. No second server was started.'}
 if($same.Count -gt  1){throw 'Multiple instances of this server are running.'}
 if(!$same.Count){
  $info=Child $exe (Quote $l.music) ($Mode -ne 'Console')
  $info.EnvironmentVariables['AMP_CAST_CONFIG_DIR']=$stateRoot
  $info.EnvironmentVariables['AMP_DEVICE_CONFIG_DIR']=$deviceRoot
  $info.EnvironmentVariables['AMP_CAST_BIND']=$l.bind
  $info.EnvironmentVariables.Remove('AMP_CAST_PASSWORD')
  $auth=Get-Content -LiteralPath (Join-Path $stateRoot 'server-auth-mode.json') -Raw -Encoding UTF8|ConvertFrom-Json
  if($auth.protected){
   Import-Module (Join-Path $PSHOME 'Modules\Microsoft.PowerShell.Security\Microsoft.PowerShell.Security.psd1') -ErrorAction Stop
   $secure=(Get-Content -LiteralPath (Join-Path $stateRoot 'lan-control.dpapi') -Raw).Trim()|ConvertTo-SecureString
   try{$credential=New-Object Net.NetworkCredential('',$secure);$info.EnvironmentVariables['AMP_CAST_PASSWORD']=$credential.Password}finally{$secure.Dispose();$credential=$null}
  }
  if($l.fixture){$info.EnvironmentVariables['AMP_CAST_DISCOVERY_PORT']='0'}
  $process=[Diagnostics.Process]::Start($info)
  if(!$process){throw 'Server could not start.'}
  Write-Output ("Started this installation's server PID "+$process.Id)
 }else{Write-Output 'This server installation is already running.'}
}finally{if($held){$gate.ReleaseMutex()};$gate.Dispose()}
if($Mode -eq 'Console'){
 if($process){$process.WaitForExit();exit $process.ExitCode}
 return
}
if($Mode -eq 'Background'){return}
$manager=Join-Path $installRoot 'manager\amp-server-manager.exe'
if(!(Test-Path -LiteralPath $manager -PathType Leaf)){throw 'The optional server manager is unavailable; the server continues headlessly.'}
$managerProfile=Join-Path $stateRoot 'manager.json'
if(!(Test-Path -LiteralPath $managerProfile)){
 @{Executable=$exe;MusicDirectory=$l.music;ConfigDirectory=$stateRoot;DeviceDirectory=$deviceRoot;Bind=$l.bind;WebUrl=$l.web_url;UseInstalledLauncher=$true}|ConvertTo-Json|Set-Content -LiteralPath $managerProfile -Encoding UTF8
}
$argument=if($Mode -eq 'Tray'){'--tray'}else{'--window'}
$info=Child $manager ($argument+' '+(Quote $managerProfile)) $true
[void][Diagnostics.Process]::Start($info)
