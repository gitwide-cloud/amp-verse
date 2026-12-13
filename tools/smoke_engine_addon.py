"""Exercise the separately packaged engine using generated local audio only."""
import hashlib, json, math, struct, subprocess, sys, tempfile, wave
from pathlib import Path
from fixture_catalog import raw, read, write
from smoke_profile import isolated_env, spawn, stop
binary = str(Path(sys.argv[1]).resolve())
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp) / 'music'; root.mkdir()
    env = isolated_env(tmp)
    with wave.open(str(root / 'tone.wav'), 'wb') as out:
        out.setparams((1, 2, 11025, 0, 'NONE', 'not compressed'))
        out.writeframes(b''.join(struct.pack('<h', int(12000*math.sin(i*2*math.pi*440/11025))) for i in range(33075)))
    def request(**extra):
        payload = dict(protocol=1, root=str(root), relative='tone.wav', draft=None)
        payload.update(extra)
        result = subprocess.run([binary], input=json.dumps(payload).encode(), env=env, capture_output=True, timeout=45, check=True)
        return json.loads(result.stdout)
    assert request(protocol=99)['status'] == 'error'
    assert not (root / '.ampverse').exists() and not (root / 'ampdj').exists(), 'Bad protocol must not start work'
    first = request()
    assert first['status'] == 'prepared', first
    key = "tracks/tone.wav.json"
    before = raw(root,key)
    assert request()['status'] == 'skipped'
    assert raw(root,key) == before
    audio_hash = hashlib.sha256((root / 'tone.wav').read_bytes()).hexdigest()
    protected = read(root, key)
    protected['cue_in'], protected['cue_out'] = 0.25, 2.5
    protected['manual_override'] = True
    protected['bpm'] = 128
    protected['analysis']['reviewed'] = True
    protected['manual_cues'] = [dict(id='fixture-manual-cue', label='Keep me', seconds=0.5, kind='hot', number=1)]
    protected['genre'] = 'Fixture reviewed genre'
    write(root, key, protected)
    refreshed = request(force=True)
    assert refreshed['status'] == 'prepared', refreshed
    after = read(root, key)
    for field in ('cue_in', 'cue_out', 'manual_override', 'bpm', 'manual_cues', 'genre'):
        assert after[field] == protected[field], ('Re-analysis changed protected work', field)
    assert after['analysis']['reviewed'] is True
    assert hashlib.sha256((root / 'tone.wav').read_bytes()).hexdigest() == audio_hash
    before = raw(root, key)
    assert request(relative='../outside.wav')['status'] == 'error'
    assert raw(root,key) == before
    draft = first['preparation']; draft['bpm'] = 127; draft['manual_override'] = True
    reviewed = request(draft=draft)
    assert reviewed['status'] == 'prepared' and reviewed['preparation']['bpm'] == 127
    assert raw(root,key) == before, 'Draft analysis must not publish canonical metadata'
print('PASS: optional process protocol, version rejection, coordinated analysis/reuse/explicit refresh, path confinement and manual draft protection')
