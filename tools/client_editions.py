"""Build standalone client folders from the verified desktop and analysis artifacts."""
import shutil
import json


def stage(desktop, engine, platform, output, extras=()):
    if platform not in ("windows", "linux"):
        raise ValueError("Unknown client platform")
    suffix = ".exe" if platform == "windows" else ""
    version = json.loads((desktop / "build.json").read_text(encoding="utf-8"))
    for name in ("basic", "full"):
        target = output / name
        target.mkdir(parents=True, exist_ok=False)
        files = ["LICENSE", "THIRD_PARTY_NOTICES.md", "amp-verse.ico"]
        if name == "basic":
            files.append("amp-basic" + suffix)
        else:
            files.extend(["amp-player" + suffix, "amp-update" + suffix, "amp-prepare" + suffix])
            if suffix:
                files.append("amp-keylock.dll")
            shutil.copytree(desktop / "addons", target / "addons")
            for extra in extras:
                if extra.suffix not in (".ampplugin", ".ampmodel"):
                    raise ValueError("Unexpected add-on")
                (target / "Install").mkdir(exist_ok=True)
                shutil.copy2(extra, target / "Install" / extra.name)
        for file in files:
            shutil.copy2(desktop / file, target / file)
        shutil.copytree(desktop / "licenses", target / "licenses")
        engine_dir = target if name == "basic" else target / "addons"
        shutil.copy2(engine, engine_dir / ("amp-engine" + suffix))
        if not suffix:
            for binary in target.rglob("amp-*"):
                if binary.is_file() and not binary.suffix:
                    binary.chmod(0o755)
        launch = ("amp-basic" if name == "basic" else "amp-player") + suffix
        (target / "START-HERE.txt").write_text(
            f"AMP Verse Client {name.title()} {version['version']}\nOpen {launch}. "
            "Use a separate folder for each edition. Install FFmpeg and FFprobe on your computer first. "
            + ("Use Remote to find a server and open its controls in your browser."
               if name == "basic" else
               "Open Add-ons to install included plug-ins from Install. Select model packs in Library preparation."),
            encoding="utf-8")
        metadata = {key: version[key] for key in ("version", "source_sha")}
        metadata.update(edition=name, platform=platform, executable=launch)
        (target / "client.json").write_text(json.dumps(metadata, indent=2), encoding="utf-8")
    return output

