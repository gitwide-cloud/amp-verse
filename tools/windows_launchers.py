"""The small Windows server launch files, shared by the installer and the in-app update."""
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LAUNCHER = "launch-windows-installed.ps1"


def server_launchers():
    """File name -> bytes for every launch file beside amp-cast.exe."""
    files = {LAUNCHER: (ROOT / "tools" / LAUNCHER).read_bytes()}
    for name, mode in {"Open AMP Verse Server.cmd": "Window", "Server Tray.cmd": "Tray",
                       "Run Server Console.cmd": "Console"}.items():
        files[name] = ('@echo off\r\npowershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0'
                       + LAUNCHER + '" -Mode ' + mode + '\r\n').encode()
    # Older manager profiles start the server through this script.
    files["Start AMP Verse Server.ps1"] = (
        '$ErrorActionPreference="Stop"\n& (Join-Path $PSScriptRoot "' + LAUNCHER + '") -Mode Background\n').encode()
    return files
