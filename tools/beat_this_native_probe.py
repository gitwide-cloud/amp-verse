"""Build and bind a developer C ABI probe to its actual header/compiler/library."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess


def sha(path):
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        while block := stream.read(1024 * 1024):
            digest.update(block)
    return digest.hexdigest()


def build(source, executable, destination):
    compiler = Path(shutil.which('cc') or '').resolve(strict=True)
    if executable.exists() or destination.exists():
        raise ValueError('ABI outputs must be new files')
    args = [str(compiler), '-std=c11', str(source), '-lsoxr', '-o', str(executable)]
    subprocess.run(args, check=True, timeout=30)
    abi = json.loads(subprocess.check_output([str(executable)], timeout=10))
    dependencies = subprocess.check_output([str(compiler), '-std=c11', '-M', str(source)], text=True, timeout=10)
    headers = {Path(p).resolve() for p in dependencies.replace('\\\n', '').split() if p.endswith('/soxr.h')}
    if len(headers) != 1:
        raise ValueError('Expected the exact compiler-selected soxr.h')
    libraries = set()
    for line in subprocess.check_output(['ldd', str(executable)], text=True, timeout=10).splitlines():
        if line.strip().startswith('libsoxr.so.') and ' => ' in line:
            libraries.add(Path(line.split(' => ', 1)[1].split(' (', 1)[0].strip()).resolve())
    if len(libraries) != 1:
        raise ValueError('Probe must link one known native resampler')
    header, library = next(iter(headers)), next(iter(libraries))
    abi.update({'native_library_path': str(library), 'native_library_sha256': sha(library),
                'header_path': str(header), 'header_sha256': sha(header),
                'compiler_path': str(compiler), 'compiler_sha256': sha(compiler),
                'compiler_version': subprocess.check_output([str(compiler), '--version'], text=True, timeout=10),
                'compiler_target': subprocess.check_output([str(compiler), '-dumpmachine'], text=True, timeout=10).strip(),
                'compile_arguments': args, 'probe_source_sha256': sha(source),
                'probe_path': str(executable), 'probe_sha256': sha(executable),
                'native_package': subprocess.check_output(['dpkg-query', '-S', str(library)], text=True, timeout=10).strip(),
                'header_package': subprocess.check_output(['dpkg-query', '-S', str(header)], text=True, timeout=10).strip()})
    with destination.open('x', encoding='utf-8') as target:
        json.dump(abi, target, indent=2, allow_nan=False)
        target.write('\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('executable', type=Path)
    parser.add_argument('destination', type=Path)
    options = parser.parse_args()
    build(options.source.resolve(strict=True), options.executable.resolve(), options.destination.resolve())
