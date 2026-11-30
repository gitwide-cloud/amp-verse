import hashlib,json,os,pathlib,socket,subprocess,tempfile,time,urllib.request,uuid,wave
binary=pathlib.Path(os.environ['AMP_SERVER_BINARY'])
assert hashlib.sha256(binary.read_bytes()).hexdigest()==os.environ['AMP_EXPECTED_BINARY_SHA256']
binary.chmod(0o700);root=pathlib.Path(tempfile.mkdtemp(prefix='amp-rc22-push-fixture-'));music=root/'music';music.mkdir()
with wave.open(str(music/'fixture.wav'),'wb') as w:
 w.setnchannels(2);w.setsampwidth(2);w.setframerate(44100);w.writeframes(bytes(44100*4))
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
env=os.environ.copy();secret=uuid.uuid4().hex;env.update(AMP_CAST_BIND=f'127.0.0.1:{port}',AMP_CAST_CONFIG_DIR=str(root/'settings'),AMP_CAST_DISCOVERY_PORT='0',AMP_ANALYSIS_ENABLED='false',AMP_CAST_PASSWORD=secret)
log=(root/'server.log').open('wb');process=subprocess.Popen([str(binary),str(music)],cwd=root,env=env,stdout=log,stderr=subprocess.STDOUT);base=f'http://127.0.0.1:{port}'
def request(path,data=None,headers=None):
 return urllib.request.urlopen(urllib.request.Request(base+path,data=None if data is None else json.dumps(data).encode(),headers={'Content-Type':'application/json',**(headers or {})}),timeout=5)
def event(stream):
 kind=None;data=[]
 while True:
  line=stream.readline().decode().rstrip('\r\n')
  if not line:
   if data:return kind,json.loads('\n'.join(data))
  elif line.startswith('event:'):kind=line[6:].strip()
  elif line.startswith('data:'):data.append(line[5:].strip())
try:
 status=None
 # Bounded fixture startup readiness only; the product subscribes after ready.
 for _ in range(80):
  assert process.poll() is None
  try:
   with request('/api/status') as response:status=json.load(response)
   if status['catalog_state']=='ready':break
  except (OSError,KeyError):pass
  time.sleep(.1)
 assert status and status['catalog_state']=='ready' and not status['running']
 headers={'x-amp-password':secret,'x-amp-server':status['server_id'],'x-amp-station':status['station_id'],'x-amp-library':status['library_id']}
 with request('/api/status/events') as stream:
  kind,ready=event(stream);assert kind=='ready' and ready['server_id']==status['server_id']
  report={'protocol':'dlna','generation':1,'sender_id':'linux-fixture','receiver_name':'Fixture speaker','state':'playing','confirmed_active':True}
  with request('/api/casting/receiver-state',report,headers) as response:assert response.status==204
  kind,changed=event(stream);assert kind=='changed',kind
  assert changed['revision']>ready['revision'] and changed['server_id']==ready['server_id']
  current=changed['status'];assert not current['running']
  assert any(v['receiver_name']=='Fixture speaker' and v['confirmed_active'] for v in current['casting']['outputs'])
 proof={'source':os.environ['AMP_EXPECTED_SOURCE'],'binary_sha256':os.environ['AMP_EXPECTED_BINARY_SHA256'],'isolated_linux_runtime':True,'public_status_sse_ready_and_actual_change':True,'single_subscription_without_status_poll_after_ready':True,'no_audio_started':True,'fixture':str(root),'test_source':os.environ.get('GITHUB_SHA'),'engine_run':int(os.environ['AMP_ENGINE_RUN'])}
 pathlib.Path(os.environ['AMP_PROOF_OUT']).write_text(json.dumps(proof,indent=2));print(json.dumps(proof))
finally:
 process.terminate()
 try:process.wait(timeout=10)
 except subprocess.TimeoutExpired:process.kill();process.wait(timeout=5)
 log.close()
