# Build state-free server packages for the in-app transaction.
# With --manager, a Windows package also carries the launcher and the tray
# manager (the "installed" package), so every server ends up as the one
# installed layout. Without it the package is core-only, for servers too old
# to accept anything else.
from pathlib import Path
import argparse, hashlib, json, zipfile, stat
from windows_launchers import server_launchers

def entries(source, manager=None):
    """Archive name -> bytes. Never includes settings, pairings or music."""
    build = json.loads((source / "build.json").read_text(encoding="utf-8-sig"))
    windows = (source / "amp-cast.exe").is_file()
    suffix = ".exe" if windows else ""
    names = ["amp-cast"+suffix, "amp-server-update"+suffix, "amp-prepare"+suffix, "build.json", "LICENSE", "THIRD_PARTY_NOTICES.md"]
    engine = "amp-engine"+suffix
    if (source / engine).is_file(): names.append(engine)
    for name in names:
        path=source/name
        if not path.is_file() or path.is_symlink(): raise ValueError("Incomplete server update: "+name)
    commit = build.get("source_sha") or build.get("commit")
    if not commit: raise ValueError("Server source identity missing")
    files = {name: (source/name).read_bytes() for name in names}
    if manager is not None and not windows: raise ValueError("The tray manager is Windows-only")
    if manager is not None:
        files.update(server_launchers())
        if manager.is_symlink() or not (manager / "amp-server-manager.exe").is_file():
            raise ValueError("Tray manager build is incomplete")
        inventory = []
        for path in sorted(manager.rglob("*")):
            if path.is_symlink(): raise ValueError("Linked tray manager file: "+str(path))
            if not path.is_file() or path.name == "build.json" and path.parent == manager: continue
            relative = path.relative_to(manager).as_posix()
            data = path.read_bytes()
            files["manager/"+relative] = data
            inventory.append({"path": relative, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()})
        files["manager/build.json"] = json.dumps({"source_commit": commit, "installed": False, "files": inventory}, indent=2).encode()
    return files, windows

def package(source, destination, manager=None):
    files, windows = entries(source, manager)
    destination.parent.mkdir(parents=True,exist_ok=True)
    with zipfile.ZipFile(destination,"w",zipfile.ZIP_DEFLATED,compresslevel=6) as archive:
        for name, data in files.items():
            info=zipfile.ZipInfo(name);info.create_system=3;info.compress_type=zipfile.ZIP_DEFLATED
            info.external_attr=(stat.S_IFREG | (0o755 if not windows and name.startswith("amp-") else 0o644))<<16
            archive.writestr(info,data)
    return list(files)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--source",type=Path,required=True);p.add_argument("--output",type=Path,required=True)
    p.add_argument("--manager",type=Path,help="Published Windows tray manager folder (Windows packages only)")
    a=p.parse_args();package(a.source,a.output,a.manager)
