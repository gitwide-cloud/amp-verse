# Generated codec fixture

`loudness-probe-tone.mp3` is a synthetic 12-second, 1 kHz mono tone generated
for extractor/MediaCodec qualification. It contains no music or third-party
recording. It ships only in the instrumentation test APK, not the player.

Generation with FFmpeg/libmp3lame:

```text
ffmpeg -f lavfi -i sine=frequency=1000:sample_rate=44100:duration=12 -af volume=2 -ac 1 -c:a libmp3lame -b:a 32k loudness-probe-tone.mp3
```

SHA256: `96c28c4829e6e446552ca4636ce63946e0ae8a5e193e056b7a60164b80f106e3`.
Independent FFmpeg `ebur128=peak=true`: -15.5 LUFS, -12.3 dBTP.
The test tolerance is 0.15 LU. The WAV fixtures are generated in disposable
test cache storage and cover source gating and silent PCM separately.
