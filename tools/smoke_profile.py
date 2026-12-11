"""Throwaway profile for smoke tests.

Smoke tests launch the real AMP Verse programs. Temporary music alone does not
keep them away from the owner's real settings, device identity, playlists or
add-ons: those live under the user's profile folders. Every program a smoke
test starts must get its environment from `isolated_env`, which points all of
those folders inside the test's own temporary directory.
"""
import atexit
import os
import shutil
import signal
import subprocess
import tempfile
from pathlib import Path

# Folders the desktop app, server and core library read their state from.
PROFILE_VARS = {
    "AMP_DEVICE_CONFIG_DIR": "device",
    "AMP_VERSE_CONFIG_DIR": "settings",
    "AMP_CAST_CONFIG_DIR": "server",
    "APPDATA": "AppData/Roaming",
    "LOCALAPPDATA": "AppData/Local",
    "USERPROFILE": "home",
    "HOME": "home",
    "XDG_CONFIG_HOME": "home/.config",
    "XDG_DATA_HOME": "home/.local/share",
    "XDG_CACHE_HOME": "home/.cache",
    "XDG_STATE_HOME": "home/.local/state",
}


def _inside_temp(path):
    temp = Path(tempfile.gettempdir()).resolve()
    allowed = [temp] + [Path(os.environ[name]).resolve() for name in ("AMP_SMOKE_TEMP_PARENT", "AMP_COORD_TEST_PARENT") if os.environ.get(name)]
    resolved = Path(path).resolve()
    return any(resolved == base or base in resolved.parents for base in allowed)


def isolated_env(root=None, **overrides):
    """A copy of this environment whose profile folders all live under `root`.

    Without `root` a separate temporary folder is made and removed at exit; use
    that when the test's own temporary folder is the music library itself.

    `root` must be inside the system temporary folder (or AMP_SMOKE_TEMP_PARENT),
    so a mistake can never point a test at real folders. Keyword overrides are
    applied last; profile folders can be overridden only with other folders
    under `root`.
    """
    if root is None:
        root = tempfile.mkdtemp(prefix="amp-smoke-profile-")
        atexit.register(shutil.rmtree, root, True)
    root = Path(root)
    if not _inside_temp(root):
        raise SystemExit(f"Smoke test profile must be a temporary folder, not {root}")
    env = dict(os.environ)
    for name, relative in PROFILE_VARS.items():
        folder = root / "profile" / relative
        folder.mkdir(parents=True, exist_ok=True)
        env[name] = str(folder)
    for name, value in overrides.items():
        value = str(value)
        if name in PROFILE_VARS and not Path(value).resolve().is_relative_to(root.resolve()):
            raise SystemExit(f"{name} must stay inside the test folder")
        env[name] = value
    return env


def spawn(args, env, **kwargs):
    """Start a program in its own process group so `stop` can end its children too."""
    if os.name == "nt":
        kwargs["creationflags"] = kwargs.get("creationflags", 0) | subprocess.CREATE_NEW_PROCESS_GROUP | subprocess.CREATE_NO_WINDOW
    else:
        kwargs["start_new_session"] = True
    return subprocess.Popen(args, env=env, **kwargs)


def stop(process, timeout=5):
    """End a program started with `spawn` and everything it started."""
    if process is None:
        return
    if process.poll() is None:
        if os.name == "nt":
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True)
        else:
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
    try:
        process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        if os.name != "nt":
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        process.kill()
        process.wait(timeout=timeout)
    if os.name != "nt":
        # Children may outlive the leader; clear what remains of the group.
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
