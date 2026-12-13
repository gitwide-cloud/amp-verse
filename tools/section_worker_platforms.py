"""Pinned native CPU runtime identities, separate from Beat This 1.22.1."""
from verify_allinone_rust_runtime import RUNTIME

PLATFORMS = {
    "linux": dict(os="linux", suffix="", runtime="libonnxruntime.so.1.22.0",
                  sha256=RUNTIME, support=[]),
    "win32": dict(os="windows", suffix=".exe", runtime="onnxruntime.dll",
                  sha256="20e5f96903515680d100e4a4a1857392264bc265a749f0734f0770906567b359",
                  support=[dict(file="onnxruntime_providers_shared.dll", bytes=22088,
                                sha256="f6223a3c9d3e39bb37fefb8dc69bc0b524deae4f45bb3e734c747d9ace6ea02d")]),
}
# The Windows DLLs are from the official CPython3.11 win_amd64 wheel:
# onnxruntime-1.22.0-cp311-cp311-win_amd64.whl
# SHA256 03d3ef7fb11adf154149d6e767e21057e0e577b947dd3f66190b212528e1db31.
# https://pypi.org/pypi/onnxruntime/1.22.0/json
