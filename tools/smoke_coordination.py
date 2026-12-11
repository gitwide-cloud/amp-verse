"""Generated files only: two devices, incremental analysis and independent servers."""
import hashlib,json,math,os,socket,struct,subprocess,sys,tempfile,time,urllib.request,urllib.error,wave
from pathlib import Path
from fixture_catalog import raw
from smoke_profile import isolated_env, spawn, stop
prepare=str(Path(sys.argv[1]).resolve());cast=str(Path(sys.argv[2]).resolve())
def port():
    with socket.socket() as s:s.bind(('127.0.0.1',0));return s.getsockname()[1]
def request(base,path,post=False,headers=None):
    req=urllib.request.Request(base+path,data=b'' if post else None,headers=headers or {})
    try:
        with urllib.request.urlopen(req,timeout=5) as r:
            b=r.read();return r.status,json.loads(b) if b else None
    except urllib.error.HTTPError as e:return e.code,None
with tempfile.TemporaryDirectory(prefix='amp-coordination-',dir=os.environ.get('AMP_COORD_TEST_PARENT')) as tmp:
    folder=Path(tmp);music=folder/'music';music.mkdir()
    for n in range(6):
        with wave.open(str(music/f'song{n}.wav'),'wb') as w:
            w.setparams((1,2,11025,0,'NONE','not compressed'))
            w.writeframes(b''.join(struct.pack('<h',int(6000*math.sin(2*math.pi*(220+n*20)*i/11025))) for i in range(11025)))
    envs=[]
    for n in range(2):
        env=isolated_env(folder/f'profile{n}',AMP_DEVICE_CONFIG_DIR=str(folder/f'profile{n}'/'device'),AMP_CAST_CONFIG_DIR=str(folder/f'profile{n}'/'server'),AMP_CAST_BIND=f'127.0.0.1:{port()}',AMP_ANALYSIS_ENABLED='false')
        envs.append(env)
    jobs=[subprocess.Popen([prepare,str(music),'--jobs','2'],env=e,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True) for e in envs]
    outputs=[]
    for p in jobs:
        out,err=p.communicate(timeout=45);assert p.returncode==0,(out,err);outputs.append(out)
    # Each song is analysed exactly once across the two computers.
    done=[line.split(' / ')[0] for out in outputs for line in out.splitlines() if ' / ' in line]
    assert sorted(done)==[f'song{n}.wav' for n in range(6)],outputs
    records={f'song{n}':raw(music,f'tracks/song{n}.wav.json') for n in range(6)}
    assert len(records)==6
    repeat=subprocess.run([prepare,str(music),'--jobs','3'],env=envs[1],capture_output=True,text=True,timeout=30)
    # Finished songs are not analysed again.
    assert repeat.returncode==0 and 'processed' not in repeat.stdout,repeat.stdout+repeat.stderr
    assert records=={f'song{n}':raw(music,f'tracks/song{n}.wav.json') for n in range(6)}
    assert json.loads((folder/'profile0/device/device.json').read_text())['id']!=json.loads((folder/'profile1/device/device.json').read_text())['id']
    def start(env):
        p=spawn([cast,str(music)],env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        base='http://'+env['AMP_CAST_BIND'];until=time.monotonic()+10
        while time.monotonic()<until:
            try:
                code,body=request(base,'/api/status')
                # The server answers 503 while its catalog is still loading.
                if code==200 and body and body.get('catalog_state')=='ready':return p,base,body
            except (OSError,ValueError):pass
            time.sleep(.05)
        stop(p);raise AssertionError('Server failed to start')
    servers=[]
    try:
        for env in envs:servers.append(start(env))
        a,b=servers;sa,sb=a[2],b[2]
        assert sa['server_id']!=sb['server_id'] and sa['station_id']!=sb['station_id']
        assert sa['library_id']==sb['library_id']
        assert sa['owner_server_id']==sa['server_id'] and sb['owner_server_id']==sb['server_id']
        assert request(a[1],'/api/start',True,{'x-amp-server':sb['server_id']})[0]==401
        assert request(a[1],'/api/start',True)[0]==204
        assert request(a[1],'/api/status')[1]['running'] and not request(b[1],'/api/status')[1]['running']
        assert request(b[1],'/api/start',True)[0]==204
        assert request(a[1],'/api/stop',True)[0]==204
        assert request(b[1],'/api/status')[1]['running']
        assert request(a[1],'/api/analysis/resume',True)[0]==204
        assert json.loads((folder/'profile0/server/server.json').read_text())['analysis_enabled'] is True
        stop(a[0])
        restart=start(envs[0]);servers[0]=restart
        assert restart[2]['server_id']==sa['server_id'] and restart[2]['station_id']==sa['station_id']
        assert restart[2]['analysis']['enabled'] is True
        # Songs finished on the two computers are shared, so the restarted
        # server's scan must end without analysing anything again.
        until=time.monotonic()+10;idle=0
        while idle<10:
            state=request(restart[1],'/api/status')[1]['analysis']
            idle=idle+1 if not state['scanning'] and state['workers']==0 else 0
            assert time.monotonic()<until,state
            time.sleep(.1)
        assert state['completed']==0 and state['failed']==0 and not state['error'],state
        assert records=={f'song{n}':raw(music,f'tracks/song{n}.wav.json') for n in range(6)}
        print('PASS: two devices coordinate six jobs exactly once; reuse preserves bytes; server IDs persist; station controls stay independent; restarted server does not redo shared analysis')
    finally:
        for p,base,_ in servers:
            if p.poll() is None:
                try:request(base,'/api/stop',True)
                except OSError:pass
        # Allow the encoder's OS handle cleanup to finish after async cancellation.
        time.sleep(.2)
        for p,_,_ in servers:stop(p)
