"""Independent pinned-upstream whole-piece events for the isolated worker."""
import hashlib
import json
import subprocess
import wave


def post_merged(merged, post):
    """Upstream aggregation returns ordered beat/downbeat tensors, not a map."""
    return post(*(head.unsqueeze(0) for head in merged))


def generate(output, encoded_cases, reference, torch, split_piece, aggregate_prediction, post, model_hash, checkpoint_hash, frontend, torchaudio, np, soxr):
    cases = []
    inputs = dict(encoded_cases)
    name = "generated-pcm16-whole"
    axis = np.arange(22050 * 60 + 293, dtype=np.float64) / 22050
    signal = .25 * np.sin(2*np.pi*75*axis) * np.exp(-24*np.remainder(axis, .5))
    signal += .06 * np.sin(2*np.pi*7100*axis) * np.exp(-65*np.remainder(axis, .25))
    for at in (0, 1488*441-1, 1488*441, 2976*441, len(signal)-1):
        signal[at] += .35
    source = output / (name + ".wav")
    with wave.open(str(source), "wb") as target:
        target.setnchannels(1); target.setsampwidth(2); target.setframerate(22050)
        target.writeframes((signal * 32767).astype("<i2").tobytes())
    decoded, rate = torchaudio.load(str(source), channels_first=False, backend="ffmpeg")
    mono = decoded.numpy().astype(np.float64).mean(axis=1).astype(np.float32)
    with torch.inference_mode():
        mel = frontend(torch.from_numpy(mono)).unsqueeze(0)
    inputs[name] = (mel, mono, source, rate, len(mono))
    for channels in (1, 2):
        name = "generated-float32-" + ("mono" if channels == 1 else "stereo")
        axis = np.arange(22050 * 8 + 193, dtype=np.float64) / 22050
        left = .37 * np.sin(2*np.pi*81*axis) * np.exp(-20*np.remainder(axis, .5))
        left += .083 * np.sin(2*np.pi*6800*axis) * np.exp(-55*np.remainder(axis, .25))
        left[0] = 1.2345678  # Headroom and non-PCM16 precision must survive.
        tracks = [left.astype(np.float32)]
        if channels == 2:
            right = (.29 * np.sin(2*np.pi*137*axis) * np.exp(-25*np.remainder(axis+.13, .5))).astype(np.float32)
            right[1] = -1.456789
            tracks.append(right)
        samples = np.stack(tracks, axis=1)
        source = output / (name + ".wav")
        torchaudio.save(str(source), torch.from_numpy(samples), 22050,
                        channels_first=False, encoding="PCM_F", bits_per_sample=32, backend="ffmpeg")
        decoded, rate = torchaudio.load(str(source), channels_first=False, backend="ffmpeg")
        if not np.array_equal(decoded.numpy(), samples):
            raise ValueError("Independent float WAV fixture lost precision or headroom")
        mono = decoded.numpy().astype(np.float64).mean(axis=1).astype(np.float32)
        with torch.inference_mode():
            mel = frontend(torch.from_numpy(mono)).unsqueeze(0)
        inputs[name] = (mel, mono, source, rate, len(mono))
    name = "generated-mp3-whole-48000"
    rate = 48000
    axis = np.arange(rate * 60 + 293, dtype=np.float64) / rate
    left = .4 * np.sin(2*np.pi*83*axis) * np.exp(-24*np.remainder(axis,.5))
    left += .06 * np.sin(2*np.pi*7100*axis) * np.exp(-65*np.remainder(axis,.25))
    right = np.roll(left, 71) * .6
    native = output / (name + ".native.wav")
    with wave.open(str(native), "wb") as target:
        target.setnchannels(2); target.setsampwidth(2); target.setframerate(rate)
        target.writeframes((np.stack((left,right),axis=1) * 32767).astype("<i2").tobytes())
    source = output / (name + ".mp3")
    subprocess.run(["/usr/bin/ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error",
                    "-i", str(native), "-map_metadata", "-1", "-c:a", "libmp3lame", "-b:a", "128k", str(source)], check=True, timeout=30)
    decoded, actual_rate = torchaudio.load(str(source), channels_first=False, backend="ffmpeg")
    if actual_rate != rate or decoded.shape[1] != 2:
        raise ValueError("Whole MP3 native geometry differs")
    mean = decoded.numpy().astype(np.float64).mean(axis=1)
    mono = soxr.resample(mean, rate, 22050).astype(np.float32)
    with torch.inference_mode():
        mel = frontend(torch.from_numpy(mono)).unsqueeze(0)
    inputs[name] = (mel, mono, source, rate, len(mean))
    for name in ("generated-pcm16-mono", "generated-pcm16-stereo", "generated-pcm16-whole",
                 "generated-float32-mono", "generated-float32-stereo",
                 "generated-mp3-stereo", "generated-mp3-stereo-44100", "generated-mp3-stereo-48000",
                 "generated-mp3-whole-48000"):
        mel, mono, source, rate, _ = inputs[name]
        if rate != 22050 and not name.startswith("generated-mp3-"):
            raise ValueError("Worker WAV fixture must use the native model rate")
        spect = mel[0]
        pieces, starts = split_piece(spect, 1500, border_size=6, avoid_short_end=True)
        predictions = []
        with torch.inference_mode():
            for piece in pieces:
                result = reference(piece.unsqueeze(0))
                predictions.append({head: result[head][0] for head in ("beat", "downbeat")})
        merged = aggregate_prediction(predictions, starts, spect.shape[0], 1500, 6, "keep_first", spect.device)
        events = post_merged(merged, post)
        values = [event[0].tolist() for event in events]
        if any(not value for value in values):
            raise ValueError("Worker reference must contain nonempty beat/downbeat events")
        cases.append({"name": name, "source": source.name,
                      "source_sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
                      "duration": len(mono) / 22050, "frames": int(spect.shape[0]), "chunks": len(pieces), "beats": values[0], "downbeats": values[1]})
    wav_cases = [case for case in cases if not case["name"].startswith("generated-mp3-")]
    value = {"protocol": 1, "model_sha256": model_hash, "checkpoint_sha256": checkpoint_hash, "cases": wav_cases}
    (output / "worker-fixtures.json").write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")
    for case in cases:
        if case["name"].startswith("generated-mp3-"):
            _, mono, _, rate, _ = inputs[case["name"]]
            path = output / (case["name"] + ".host-reference.f32")
            path.write_bytes(mono.astype("<f4").tobytes())
            case.update({"native_rate":rate, "native_channels":2,
                         "reference":{"file":path.name,"sha256":hashlib.sha256(path.read_bytes()).hexdigest()}})
    value = {"protocol": 2, "model_sha256": model_hash, "checkpoint_sha256": checkpoint_hash, "cases": cases}
    (output / "decoded-host-fixtures.json").write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")
    return len(wav_cases)
