"""Generated, hash-verified float64 resampling oracles; never reads owner audio."""
import hashlib
from pathlib import Path
import subprocess
import os
import zipfile


def fingerprint(path):
    digest = hashlib.sha256()
    with path.open('rb') as source:
        while block := source.read(1024 * 1024):
            digest.update(block)
    return digest.hexdigest()


def generate(output, np, soxr):
    """Use the actual pinned wheel default HQ, including its bundled library."""
    wheel = Path(os.environ["AMP_SOXR_WHEEL"])
    expected_wheel = "a3f16810dd649ab1f433991d2a9661e9e6a116c2b4101039b53b3c3e90a094fc"
    if soxr.__version__ != "0.5.0.post1" or wheel.stat().st_size != 248455 or fingerprint(wheel) != expected_wheel:
        raise ValueError("Resampling requires the exact pinned CPython312 Linux wheel")
    import soxr.soxr_ext as extension
    with zipfile.ZipFile(wheel) as archive:
        extensions = [name for name in archive.namelist() if name.startswith("soxr/soxr_ext") and name.endswith(".so")]
        if len(extensions) != 1 or hashlib.sha256(archive.read(extensions[0])).hexdigest() != fingerprint(Path(extension.__file__)):
            raise ValueError("Loaded SoXR extension differs from the pinned wheel")
        if hashlib.sha256(archive.read("soxr/__init__.py")).hexdigest() != fingerprint(Path(soxr.__file__)):
            raise ValueError("Loaded SoXR wrapper differs from the pinned wheel")
    def store(name, values):
        path = output / name
        path.write_bytes(np.asarray(values, dtype='<f8').tobytes())
        return {'file': path.name, 'sha256': fingerprint(path)}
    cases = []
    for rate in (16000, 44100, 48000):
        for count in (1, 513, 1001, rate * 8 + 17):
            t = np.arange(count, dtype=np.float64) / rate
            signal = .4 * np.sin(2 * np.pi * 83 * t) * np.exp(-24 * np.remainder(t, .5))
            signal += .04 * np.sin(2 * np.pi * min(15000, rate * .4) * t)
            signal[0] += .3
            signal[count // 2] += .2
            signal[-1] -= .1
            expected = soxr.resample(signal, rate, 22050)
            name = f'hq-{rate}-{count}'
            cases.append({'name': name, 'source_rate': rate, 'source_samples': count,
                          'output_samples': len(expected), 'input': store(name + '.input.f64', signal),
                          'output': store(name + '.output.f64', expected)})
    signal = np.zeros(513, dtype=np.float64)
    signal[0], signal[-1] = .5, -.25
    name = 'matching-rate-bypass'
    cases.append({'name': name, 'source_rate': 22050, 'source_samples': len(signal),
                  'output_samples': len(signal), 'input': store(name + '.input.f64', signal),
                  'output': store(name + '.output.f64', signal)})
    # The system native library is a separate build from the wheel's bundled one.
    # Record both rather than silently changing the Python oracle's linkage.
    candidates = []
    for line in subprocess.check_output(['/sbin/ldconfig', '-p'], text=True, timeout=10).splitlines():
        if line.strip().startswith('libsoxr.so.0 ') and 'x86-64' in line:
            candidates.append(Path(line.split('=>', 1)[1].strip()).resolve())
    if len(set(candidates)) != 1:
        raise ValueError('Expected one explicit x86-64 system libsoxr')
    library = candidates[0]
    return cases, {'wheel_file':wheel.name, 'wheel_sha256':expected_wheel,
                   'system_path': str(library), 'system_sha256': fingerprint(library),
                   'python_extension_sha256': fingerprint(Path(extension.__file__)),
                   'python_libsoxr_version': soxr.__libsoxr_version__,
                   'python_soxr_version': soxr.__version__,
                   'scope': 'Pinned wheel HQ versus recorded system native build, not assumed identical'}
