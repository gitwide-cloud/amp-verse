"""Developer-only, pinned checkpoint inspection; no inference or player wiring."""
import argparse
import hashlib
import json
import pickletools
from pathlib import Path, PurePosixPath
import sys
import urllib.request
import zipfile

REVISION = "379e5fd010b3fdd0ee8381ff8cbcfa51d70b5c19"
BYTES = 1400571
FOLDS = (
    ("harmonix-fold0-0vra4ys2.pth", "0db596dfb0995f41d62f6267d76a9d54c046f1649bd35e1dbeca0c5f9a7b8acd"),
    ("harmonix-fold1-3ozjhtsj.pth", "607b4864eaabccd4f6951410d5ea6676666ad1cfa6ce2e18bc99f3824b77c3b7"),
    ("harmonix-fold2-gmgo0nsy.pth", "67c28ec7ca612d365e5fcb152f6530eb53e34c4303940afb30fd17a295c958a4"),
    ("harmonix-fold3-i92b7m8p.pth", "446d05672b2669cdb7d9b8bbbc228a4f3592484335a7995cca89a744e3950ddc"),
    ("harmonix-fold4-1bql5qo0.pth", "96327222ab9b33c005388b788ba602f529aa03cc4dde1c859c011f1004490493"),
    ("harmonix-fold5-x4z5zeef.pth", "c87f162a1090290bcbb863688746784919cf912c56744fb3d81a1a7dba3b114e"),
    ("harmonix-fold6-x7t226rq.pth", "13e7e639bf30fcd3fa049ad863088773a4e57b06d7c68581385b3ef625c60688"),
    ("harmonix-fold7-qwwskhg6.pth", "b888b7fba95efa3d5a37ca013fe7efe2741621ea9ca335e6b2723e4fd0fade57"),
)
MODEL_CONFIG = (
    "model", "sample_rate", "fps", "hop_size", "window_size", "dim_input",
    "dim_embed", "depth", "num_heads", "kernel_size", "dilation_factor",
    "dilation_max", "double_attention", "instrument_attention", "mlp_ratio",
    "qkv_bias", "layer_norm_eps", "act_conv", "act_transformer", "drop_attention",
    "drop_conv", "drop_hidden", "drop_path", "learn_rhythm", "learn_structure",
    "lookahead", "fmin", "fmax", "num_bands",
)


def download(path, url, size, digest):
    """Retain an incomplete/rejected file; never replace or try another source."""
    with path.open("xb") as output, urllib.request.urlopen(url, timeout=60) as response:
        count = 0
        hashed = hashlib.sha256()
        while block := response.read(65536):
            count += len(block)
            if count > size:
                raise ValueError("Checkpoint exceeds pinned size: " + path.name)
            output.write(block)
            hashed.update(block)
    if count != size or hashed.hexdigest() != digest:
        raise ValueError("Checkpoint size/hash differs: " + path.name)


def archive_inventory(path):
    """Inspect pickle opcodes without executing them or extracting ZIP members."""
    with zipfile.ZipFile(path) as archive:
        members = archive.infolist()
        names = [m.filename for m in members]
        if (len(members) > 512 or len(set(names)) != len(names)
                or sum(m.file_size for m in members) > 32 * 1024 * 1024):
            raise ValueError("Checkpoint archive inventory exceeds bounds")
        for name in names:
            relative = PurePosixPath(name)
            if relative.is_absolute() or ".." in relative.parts or ":" in name or "\\" in name:
                raise ValueError("Unexpected checkpoint member path")
        pickles = [m for m in members if m.filename.endswith("/data.pkl")]
        if len(pickles) != 1 or pickles[0].file_size > 256 * 1024:
            raise ValueError("Expected one bounded checkpoint pickle")
        globals_found = set()
        opcodes = 0
        for operation, argument, _ in pickletools.genops(archive.read(pickles[0])):
            opcodes += 1
            if opcodes > 100000:
                raise ValueError("Checkpoint pickle exceeds opcode budget")
            if operation.name == "GLOBAL":
                globals_found.add(argument)
            # This inventory is deliberately not an unsafe-global allowlist.
        return dict(members=len(members), uncompressed_bytes=sum(m.file_size for m in members),
                    pickle_bytes=pickles[0].file_size, opcodes=opcodes,
                    literal_globals=sorted(globals_found), pickle_executed=False)


def plain(value, depth=0, budget=None):
    """Bounded JSON-compatible config, never arbitrary object reconstruction."""
    if budget is None:
        budget = [10000]
    budget[0] -= 1
    if budget[0] < 0 or depth > 20:
        raise ValueError("Checkpoint config exceeds bounds")
    if value is None or type(value) in (bool, int, float, str):
        if isinstance(value, str) and len(value) > 4096:
            raise ValueError("Checkpoint config string exceeds bounds")
        # JSON refuses NaN/Infinity below; do not turn them into strings.
        return value
    if type(value) in (list, tuple) and len(value) <= 2048:
        return [plain(v, depth + 1, budget) for v in value]
    if type(value) is dict and len(value) <= 2048 and all(type(k) is str for k in value):
        return {k: plain(v, depth + 1, budget) for k, v in value.items()}
    raise ValueError("Checkpoint config is not a bounded plain mapping/list")


def load_checked_weights(path, torch):
    unsafe = torch.serialization.get_unsafe_globals_in_checkpoint(path)
    if unsafe:
        raise ValueError("Restricted loading requires unsupported globals: " + repr(unsafe))
    checkpoint = torch.load(path, map_location="cpu", weights_only=True)
    if type(checkpoint) is not dict or "config" not in checkpoint or "state_dict" not in checkpoint:
        raise ValueError("Checkpoint is missing config/state_dict")
    config = plain(checkpoint["config"])
    if type(config) is not dict:
        raise ValueError("Checkpoint config must be a plain mapping")
    encoded = json.dumps(config, allow_nan=False, sort_keys=True).encode()
    state = checkpoint["state_dict"]
    if not isinstance(state, dict) or not 1 <= len(state) <= 512:
        raise ValueError("Unexpected checkpoint tensor map")
    tensors = []
    total = 0
    for name, value in state.items():
        if type(name) is not str or len(name) > 512 or type(value) is not torch.Tensor:
            raise ValueError("Unexpected checkpoint state entry")
        total += value.numel() * value.element_size()
        if total > 32 * 1024 * 1024 or value.ndim > 8 or value.device.type != "cpu":
            raise ValueError("Checkpoint tensor inventory exceeds bounds")
        if value.is_floating_point() and not bool(torch.isfinite(value).all()):
            raise ValueError("Checkpoint has non-finite weights")
        tensors.append(dict(name=name, shape=list(value.shape), dtype=str(value.dtype)))
    metadata = dict(config_keys=sorted(config), config_sha256=hashlib.sha256(encoded).hexdigest(),
                model_config={k: config[k] for k in MODEL_CONFIG if k in config},
                tensors=sorted(tensors, key=lambda t: t["name"]), tensor_bytes=total,
                unsafe_globals=unsafe, weights_only=True, inference_executed=False)
    return dict(config=config, state_dict=state), metadata


def inspect_weights(path, torch):
    _, metadata = load_checked_weights(path, torch)
    return metadata


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--restricted-load", action="store_true")
    args = parser.parse_args()
    if not args.output.is_absolute():
        raise ValueError("Choose an absolute fresh developer output directory")
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status="running", revision=REVISION, scope="checkpoint inventory only",
                  restricted_load_requested=args.restricted_load,
                  tool_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                  python=sys.version,
                  owner_media_touched=False, inference_executed=False, cases=[])
    try:
        torch = None
        if args.restricted_load:
            import torch
            if torch.__version__ != "2.6.0+cpu":
                raise ValueError("This experiment requires torch2.6.0+cpu")
            torch.set_num_threads(2)
            torch.set_num_interop_threads(1)
            report["torch"] = torch.__version__
        for name, digest in FOLDS:
            path = args.output / name
            case = dict(file=name, expected_sha256=digest, expected_bytes=BYTES, status="running")
            report["cases"].append(case)
            url = f"https://huggingface.co/taejunkim/allinone/resolve/{REVISION}/{name}"
            download(path, url, BYTES, digest)
            case["verified_sha256"] = digest
            case["verified_bytes"] = path.stat().st_size
            case["archive"] = archive_inventory(path)
            if torch is not None:
                case["weights"] = inspect_weights(path, torch)
            with path.open("rb") as stream:
                if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                    raise ValueError("Checkpoint changed during inspection")
            case["input_unchanged"] = True
            case["status"] = "passed"
            print("Inspected " + name, flush=True)
        if torch is not None:
            signatures = [c["weights"]["tensors"] for c in report["cases"]]
            if any(s != signatures[0] for s in signatures[1:]):
                raise ValueError("Fold tensor names/shapes/dtypes disagree")
            configs = [c["weights"]["model_config"] for c in report["cases"]]
            if any(c != configs[0] for c in configs[1:]):
                raise ValueError("Fold model configurations disagree")
        report["status"] = "passed"
    except Exception as error:
        report["status"] = "failed"
        report["error"] = str(error)
        if report["cases"] and report["cases"][-1]["status"] == "running":
            report["cases"][-1]["status"] = "failed"
        raise
    finally:
        if sys.platform == "linux":
            import resource
            report["peak_rss_bytes"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024
            if report["peak_rss_bytes"] > 2 * 1024 ** 3:
                report["status"] = "failed"
                report["error"] = "Checkpoint inspection exceeded the 2GiB observed RSS budget"
        (args.output / "receipt.json").write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
        if report["status"] == "failed" and "Checkpoint inspection exceeded" in report.get("error", ""):
            raise ValueError(report["error"])


if __name__ == "__main__":
    main()
