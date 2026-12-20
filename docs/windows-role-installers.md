# Windows Desktop and Server packages

These candidate packages provide a fresh per-user installation or update the
single existing installation. Extract locally and open `Install AMP Verse.cmd`,
then choose the existing music folder. Server means the music folder to serve to
your AMP devices. No Python or Rust is needed on the receiving PC.

Desktop uses `%LOCALAPPDATA%\Programs\AMP Verse`; Server uses
`%LOCALAPPDATA%\Programs\AMP Verse Server`. A unique legacy `AMP Verse Server*`
installation is updated instead. Existing launchers, profiles, identities and
runtime behavior are preserved by the existing transactional updater. Ambiguous
installations are refused; no extra preview installation is created.

Fresh Server is code-free on the trusted LAN, with music sharing enabled and
analysis (Genius) on. Its controls are in the server Library. `-ProtectedMode` explicitly selects an account-bound
protected code. The local Show Access Code helper explains code-free mode. No
startup entry, service or firewall rule is installed. The optional ordinary
Start-menu shortcut opens the app. Server's installed folder also provides
`Open AMP Verse Server.cmd`, `Server Tray.cmd` and `Run Server Console.cmd`.
Closing the manager leaves the server running. The embedded web view requires
WebView2; the console and browser controls work independently of it.

### One server installation

Every Windows server ends up the same way: `installed-launch.json`, the
launcher, the tray manager, Start menu and desktop shortcuts, and start with
Windows (the tray icon opens the web UI, like Plex). Servers get there on their
own:

- In-app updates use the `server-installed-windows-x86_64` package
  (`amp-server-installed-windows-<tag>.zip`), which carries the launcher
  scripts and `manager/` next to the server files. The core-only
  `amp-server-windows-<tag>.zip` stays published for servers too old to accept
  anything else; once they run the new core they take the installed package.
- A server that starts without a launcher beside it downloads the launcher and
  tray of the release it already runs. Its server files are not touched.
- A server with a launcher but no `installed-launch.json` writes one from its
  running settings (music folder, settings folder, device folder, bind) and
  saves its current password with Windows' per-user protection, so its identity,
  pairings and password stay the same. Old shortcuts that pointed at this folder
  are pointed at the launcher; an old Startup-folder shortcut is removed because
  the Run entry now starts the server.
- A server not started by the launcher opens its tray itself.

- Full local-network access for the whole server: Windows Firewall rules in
  the "AMP Verse" group, inbound from the local subnet on any network profile.
  One rule per server port whatever program holds it (the web/Library/stream
  port from `bind`, UDP 18787 discovery) and one per AMP Verse program in the
  install folder (amp-cast, the engine, the tray manager and the rest). The
  rules outlive updates, so Windows asks for administrator approval only when
  the server's rules are missing, normally once at install. Declining is
  remembered (`lan_access_declined` in `windows-integration.json`; set it to
  false to be asked again). A server that only listened on this computer binds
  to `0.0.0.0` when it adopts the layout; `-LoopbackOnly` installs never ask.
  Access from outside the home network is left to a VPN or tunnel you set up.

A desktop folder that also hosts the server is left to the desktop.

For unattended installation:

```powershell
.\install-windows-package.ps1 -MusicDirectory "$env:USERPROFILE\Music" -NoStart
```

## Producing the unpublished candidate packages

Use extracted, checksum-verified Desktop, Engine and Server artifacts from the
same reviewed source build. Keep their original `build.json` records. On an
official Visual Studio Windows build runner, export the installed toolchain's
redistributable CRT; this never installs the global redistributable:

```powershell
.\tools\export_windows_crt.ps1 -Destination $env:TEMP\amp-staging\crt
python tools/package_windows_installers.py --role Desktop --application $env:TEMP\amp-staging\desktop --engine $env:TEMP\amp-staging\engine --codec-archive $env:TEMP\amp-staging\ffmpeg-9.1-essentials_build.zip --crt-directory $env:TEMP\amp-staging\crt --output $env:TEMP\amp-staging\desktop-installer --run-id BUILD_RUN_ID
python tools/package_windows_installers.py --role Server --application $env:TEMP\amp-staging\server --codec-archive $env:TEMP\amp-staging\ffmpeg-9.1-essentials_build.zip --crt-directory $env:TEMP\amp-staging\crt --output $env:TEMP\amp-staging\server-installer --run-id SERVER_RUN_ID
Compress-Archive -Path $env:TEMP\amp-staging\desktop-installer\* -DestinationPath $env:TEMP\amp-staging\AMP-Verse-Windows-Desktop.zip
Compress-Archive -Path $env:TEMP\amp-staging\server-installer\* -DestinationPath $env:TEMP\amp-staging\AMP-Verse-Windows-Server.zip
Get-FileHash $env:TEMP\amp-staging\AMP-Verse-Windows-*.zip -Algorithm SHA256
```

The codec archive uses the existing pinned `setup_ci_ffmpeg.py` policy. Bundled
executables, original FFmpeg license and builder README, Microsoft-signed
app-local CRT files, original Microsoft redist/license container and provenance
are inventoried. The Microsoft installer container is retained, never executed.
No DLL is taken from System32. Installer script hashes are recorded separately
from application source; packaging does not confer audio/hardware qualification.

Before uploading candidate archives, run both PowerShell editions against
`tools/test_windows_first_install.ps1`, the Python packager unit tests, and the
isolated real-binary fresh-start/restart smoke. Retain fixture and component
receipts. The fixture switch accepts only disposable D-drive cache children and
refuses shortcuts; it is not a second household installation.
