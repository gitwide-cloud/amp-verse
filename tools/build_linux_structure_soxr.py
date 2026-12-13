"""Developer-only Linux source build and ABI receipt; no download or installation."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import platform
import shutil
import stat
import subprocess
import xml.etree.ElementTree as ET
import zipfile

from package_structure_model import SOURCE_COMMIT, SOURCE_SHA, PREFIX, BUILD_CONFIGURATION


def sha(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def archive_bytes(path):
    with Path(path).open("rb") as stream:
        data = stream.read(4 * 1024 * 1024 + 1)
    if len(data) > 4 * 1024 * 1024 or hashlib.sha256(data).hexdigest() != SOURCE_SHA:
        raise ValueError("Complete pinned SoXR source archive differs")
    return data


def extract_source(data, destination):
    """Preserve the original source, including its internal Unix aliases."""
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        members = archive.infolist()
        if len(members) > 4096 or sum(m.file_size for m in members) > 64 * 1024 * 1024:
            raise ValueError("Source archive exceeds bounds")
        seen = set()
        for member in members:
            name = member.filename
            path = PurePosixPath(name)
            if (not name.startswith(PREFIX) or path.is_absolute() or ".." in path.parts
                    or "\\" in name or ":" in name or name.casefold() in seen):
                raise ValueError("Unsafe or duplicate source member")
            seen.add(name.casefold())
        destination.mkdir(exist_ok=False)
        links = []
        for member in members:
            path = destination.joinpath(*PurePosixPath(member.filename).parts)
            if not path.parent.resolve().is_relative_to(destination.resolve()):
                raise ValueError("Source parent resolves outside its root")
            if member.is_dir():
                path.mkdir(parents=True, exist_ok=True)
                continue
            path.parent.mkdir(parents=True, exist_ok=True)
            content = archive.read(member)
            mode = member.external_attr >> 16
            if stat.S_ISLNK(mode):
                target = content.decode("utf-8")
                if (len(content) > 4096 or PurePosixPath(target).is_absolute()
                        or "\\" in target or ":" in target
                        or not (path.parent / target).resolve().is_relative_to(destination.resolve())):
                    raise ValueError("Source alias escapes its root")
                path.symlink_to(target)
                links.append(path)
            else:
                with path.open("xb") as file:
                    file.write(content)
                if mode & 0o777:
                    path.chmod(mode & 0o777)
        for path in links:
            if not path.resolve(strict=True).is_relative_to(destination.resolve()):
                raise ValueError("Source alias resolves outside its root")
    return destination / PREFIX.rstrip("/")


def inventory(root):
    result = {}
    for path in sorted(root.rglob("*")):
        name = path.relative_to(root).as_posix()
        if path.is_symlink():
            result[name] = {"link": os.readlink(path)}
        elif path.is_file():
            result[name] = {"sha256": sha(path), "mode": stat.S_IMODE(path.stat().st_mode)}
    return result


def test_receipt(path):
    if path.stat().st_size > 4 * 1024 * 1024:
        raise ValueError("CTest result exceeds bounds")
    root = ET.fromstring(path.read_bytes())
    cases = root.findall(".//testcase")
    if (len(cases) != 9 or len({case.get("name") for case in cases}) != 9
            or any(case.find(tag) is not None for case in cases for tag in ("failure", "error", "skipped"))):
        raise ValueError("All nine original source tests must run and pass")
    return {"tests_passed": 9, "tests_failed": 0}


def tool(name):
    found = shutil.which(name)
    if not found:
        raise ValueError(f"Required developer tool unavailable: {name}")
    return Path(found).resolve(strict=True)


def run(arguments, log, *, timeout, env=None):
    with log.open("xb") as stream:
        subprocess.run([str(a) for a in arguments], stdout=stream, stderr=subprocess.STDOUT,
                       check=True, timeout=timeout, env=env)


def build(archive, output, probe_source):
    if platform.system() != "Linux" or platform.machine() not in ("x86_64", "AMD64"):
        raise ValueError("This qualification requires Linux x86_64")
    data = archive_bytes(archive)
    if output.exists():
        raise ValueError("Keep previous evidence; choose a fresh build directory")
    compiler, cmake, ctest = tool("cc"), tool("cmake"), tool("ctest")
    output.mkdir(parents=True)
    source = extract_source(data, output / "source")
    original = inventory(source)
    native = output / "build"
    run([cmake, "-S", source, "-B", native, "-DCMAKE_C_COMPILER=" + str(compiler),
         "-DBUILD_SHARED_LIBS=ON", "-DBUILD_TESTS=ON", "-DBUILD_EXAMPLES=OFF",
         "-DWITH_OPENMP=OFF", "-DWITH_LSR_BINDINGS=OFF", "-DWITH_AVFFT=OFF",
         "-DWITH_DEV_TRACE=OFF", "-DCMAKE_BUILD_TYPE=Release"], output / "configure.log", timeout=120)
    run([cmake, "--build", native, "--parallel", "2"], output / "build.log", timeout=240)
    tests = output / "tests.xml"
    run([ctest, "--test-dir", native, "--output-on-failure", "--output-junit", tests],
        output / "tests.log", timeout=120)
    counts = test_receipt(tests)
    candidates = [p for p in (native / "src").glob("libsoxr.so.*") if p.is_file() and not p.is_symlink()]
    if len(candidates) != 1:
        raise ValueError("Expected exactly one source-built shared resampler")
    library = candidates[0].resolve(strict=True)
    probe = output / "abi-probe"
    arguments = [compiler, "-std=c11", "-I", source / "src", probe_source, library,
                 "-Wl,-rpath," + str(library.parent), "-o", probe]
    run(arguments, output / "probe-build.log", timeout=30)
    environment = dict(os.environ, LD_LIBRARY_PATH=str(library.parent))
    dependencies = subprocess.check_output([tool("ldd"), probe], text=True, timeout=10, env=environment)
    loaded = {Path(line.split(" => ", 1)[1].split(" (", 1)[0].strip()).resolve(strict=True)
              for line in dependencies.splitlines()
              if line.strip().startswith("libsoxr.so.") and " => " in line}
    if loaded != {library}:
        raise ValueError("ABI probe did not load the selected source-built resampler")
    abi = json.loads(subprocess.check_output([probe], timeout=10, env=environment))
    expected = dict(io_size=32, io_align=8, io_offsets=[0, 4, 8, 16, 24],
                    quality_size=48, quality_align=8, quality_offsets=[0, 8, 16, 24, 32, 40],
                    enum_size=4, ulong_size=8, float64_split=5, hq=4, version="libsoxr-0.1.3")
    if abi != expected or inventory(source) != original:
        raise ValueError("ABI differs or original source changed during the build")
    abi.update(native_library_path=str(library), native_library_sha256=sha(library),
               header_path=str(source / "src/soxr.h"), header_sha256=sha(source / "src/soxr.h"),
               compiler_path=str(compiler), compiler_sha256=sha(compiler),
               compiler_version=subprocess.check_output([compiler, "--version"], text=True, timeout=10),
               compiler_target=subprocess.check_output([compiler, "-dumpmachine"], text=True, timeout=10).strip(),
               compile_arguments=[str(a) for a in arguments], probe_source_sha256=sha(probe_source),
               probe_path=str(probe), probe_sha256=sha(probe))
    receipt = dict(status="passed", source_commit=SOURCE_COMMIT, source_archive_sha256=SOURCE_SHA,
                   library_sha256=sha(library), compiler_sha256=sha(compiler), probe_sha256=sha(probe),
                   probe_source_sha256=sha(probe_source), unmodified_source=True,
                   configuration=BUILD_CONFIGURATION, **counts,
                   cmake_sha256=sha(cmake), ctest_sha256=sha(ctest),
                   cmake_version=subprocess.check_output([cmake, "--version"], text=True, timeout=10),
                   ctest_version=subprocess.check_output([ctest, "--version"], text=True, timeout=10),
                   source_build_tool_sha256=sha(Path(__file__)))
    for name, value in (("abi.json", abi), ("source-build.json", receipt)):
        with (output / name).open("x", encoding="utf-8") as file:
            json.dump(value, file, indent=2, allow_nan=False)
            file.write("\n")
    return receipt


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--probe-source", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(build(args.archive.resolve(strict=True), args.output.resolve(), args.probe_source.resolve(strict=True))))
