const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
// Song rows have one ☰; these stand in for its menu items so the tests can pick one.
const songItems=p=>{const row=p.get('tracks').children[0],menu=row.children[row.children.length-1].children[0];return ['Play','Add to queue','Load on deck A','Load on deck B','Prepare in Lab','Add to playlist'].map(label=>({textContent:label,onclick:async()=>{await menu.onclick();const item=p.get('menu-sheet').children[0].children.find(n=>n.textContent===label);assert(item,label+' is in the song ☰');await item.onclick();}}));};

test('opening directly on DJ connects Requests after initial source authentication and never starts browser audio',async()=>{const p=page(true,false,false,false,'',false,'#dj');await p.settle();assert.equal(p.get('dj-requests-search').disabled,false);assert.match(p.get('dj-requests-status').textContent,/Fixture host/);p.get('dj-requests-search').value='Generated';await p.get('dj-requests-refresh').onclick();await p.settle();assert.match(p.get('dj-requests-status').textContent,/1 match/);const row=p.get('dj-requests-results').children[0];await row.children[1].onclick();assert.match(p.get('dj-requests-status').textContent,/Queued on fixture host/);assert(!p.calls.some(c=>/\/api\/(player\/play|start|stop)/.test(c.url)));assert.equal(p.get('player-audio').played,undefined);});
function page(initiallySignedIn=false,emptyFile=false,googleCast=false,serverSpeakers=false,search='',serverOutputControl=false,initialHash='',dlnaCast=false){
 class Element {constructor(id=''){this.id=id;this.children=[];this.value='';this.textContent='';this.dataset={};this.classList={toggle(){}};}addEventListener(name,fn){this[name]=fn;}append(...nodes){this.children.push(...nodes);}replaceChildren(...nodes){this.children=nodes;}setAttribute(){}focus(){this.focused=true;}querySelector(){return null;}pause(){this.pauseCalls=(this.pauseCalls||0)+1;this.paused=true;}async play(){this.played=true;}load(){}click(){this.clicked=true;}remove(){this.removed=true;}removeAttribute(){}get options(){return this.children;}get selectedOptions(){return this.children.filter(option=>option.selected);}}
 const elements=new Map(),get=id=>{if(!elements.has(id))elements.set(id,new Element(id));return elements.get(id);};
 let stream;const snapshot=()=>({server_id:"server",station_id:"station",capabilities:{status_events:1},listeners:0,running:serverPlaying,source:serverPlaying?"player_queue":"",server_output:serverSpeakers});
 let signedIn=initiallySignedIn,failPlaylists=false,serverPlaying=false;
 const calls=[];
 const response=(status,data)=>({blob:async()=>new Blob([JSON.stringify(data)],{type:"application/json"}),status,ok:status>=200&&status<300,text:async()=>typeof data==='string'?data:JSON.stringify(data),json:async()=>data});
 const fetch=async(url,options)=>{calls.push({url,options});assert.equal(options.credentials,'same-origin');if(url==='/api/web-pages')return response(200,[{name:'<Printer>',role:'Network device',url:'http://192.168.1.23:8080/'}]);if(url==='/api/studio/session'){if(options.headers['x-amp-password']!=='pairing-code')return response(401,'');signedIn=true;return response(200,{signed_in:true});}if(url==='/api/studio/session/logout'){signedIn=false;return response(204,{});}if(url==='/api/status')return response(200,{running:serverPlaying,source:serverPlaying?'player_queue':'',server_output:serverSpeakers,listeners:0,now_playing:serverPlaying?'Generated song':null});if(!signedIn)return response(401,'');if(url==='/api/mix-reports/flag')return response(200,{queued:true});if(url.startsWith('/api/mix-reports/export/'))return response(200,{version:1,records:[]});if(url==='/api/station/requests')return response(200,options.method==='POST'?{ok:true,status:'Queued on fixture host'}:{available:true,session:7,epoch:'process',library_id:'fixture-library',host:'Fixture host',pending:[]});if(url==='/api/studio/bootstrap')return response(200,{capabilities:{status_events:1,library:true,google_cast_server_owned:googleCast,dlna_cast_server_owned:dlnaCast,server_output_control:serverOutputControl},library_id:'fixture-library'});if(url==='/api/google-cast/discover')return response(200,{devices:[{id:'speaker-fixture',name:'Generated kitchen speaker'},{id:'office-fixture',name:'Generated office speaker'}]});if(url==='/api/dlna/discover')return response(200,{devices:[{id:'dlna-test',name:'Generated den speaker'}]});if(url==='/api/dlna/start/dlna-test')return response(503,{error:'Speaker unavailable'});if(url==='/api/dlna/stop/dlna-test')return response(204,{});if(url==='/api/google-cast/start')return response(200,{session:{state:'loading',message:'Waiting for receiver'}});if(url==='/api/google-cast/status')return response(200,{server_owned:true,session:{state:'loading',device:'Generated kitchen speaker',message:'Waiting for receiver playback confirmation'}});if(url==='/api/google-cast/stop/speaker-fixture')return response(200,{session:{state:'stopping'}});if(url==='/api/studio/playlists')return failPlaylists?response(503,{error:'Saved playlists are busy. Wait a moment and retry.'}):response(200,{playlists:[],smart_revision:{playlists:[]}});if(url==='/api/station/playlists')return failPlaylists?response(503,{error:'Saved playlists are busy. Wait a moment and retry.'}):response(200,{playlists:[]});if(url.startsWith('/api/player/audio?')&&options.method==='HEAD')return response(emptyFile?422:200,{});if(url.startsWith('/api/player/playlist?'))return response(200,{library_id:'fixture-library',kind:'playlist',selection_mode:'ordered',tracks:[{path:'artist/song.wav',title:'Generated song'},{path:'artist/song.wav',title:'Generated song'}]});if(url==='/api/player/play'){serverPlaying=true;stream.callbacks.snapshot(snapshot());return response(204,{});}if(url==='/api/player/queue')return response(204,{});if(url==='/api/stop'){serverPlaying=false;stream.callbacks.snapshot(snapshot());return response(204,{});}if(url.startsWith('/api/studio/tracks'))return response(200,{tracks:emptyFile?[{id:0,path:'empty.wav',title:'Empty fixture'}]:[{id:17,path:'artist/song.wav',title:'Generated song'}],total:1});throw Error('Unexpected route '+url);};
 const downloads=new Element('downloads');const sandbox={document:{body:downloads,getElementById:get,createElement:()=>new Element(),querySelectorAll:()=>[]},window:{addEventListener(){},confirm:()=>true},crypto:require('node:crypto').webcrypto,location:{hash:initialHash,search},history:{replaceState(){}},fetch,AbortController,clearTimeout,setTimeout(){},Audio:Element,URL:class extends URL {static createObjectURL(){return 'blob:fixture-report';}static revokeObjectURL(){}},URLSearchParams,console};
 if(search==='?control=source'){get('player-output').value='device';get('remote-output').value='device';get('player-audio').src='existing-browser-track';get('player-audio').paused=false;}
 sandbox.AmpStatusStream=class {constructor(callbacks){stream=this;this.callbacks=callbacks;this.active=false;}close(){this.active=false;}connect(){this.active=true;this.callbacks.snapshot(snapshot());this.callbacks.ready();}};
 vm.runInNewContext(fs.readFileSync(__dirname+'/../../../assets/web/dj-requests.js','utf8'),sandbox);vm.runInNewContext(fs.readFileSync(__dirname+'/studio.js','utf8'),sandbox);
 return {get,calls,stream,downloads,setFail:()=>{failPlaylists=true;},settle:()=>new Promise(resolve=>setImmediate(resolve))};
}
test('initial unauthorized opens sign-in without password retry loop; login clears password and refresh uses cookie',async()=>{
 const p=page();await p.settle();assert.equal(p.get('access-panel').open,true);assert.match(p.get('message').textContent,/Sign in/);assert.equal(p.calls.filter(c=>c.url==='/api/studio/session').length,0);
 p.get('password').value='pairing-code';await p.get('access').onsubmit({preventDefault(){}});await p.settle();assert.equal(p.get('password').value,'');assert.equal(p.get('access-panel').open,false);assert.match(p.get('connection').textContent,/Signed in/);
 const afterLogin=p.calls.slice(p.calls.findIndex(c=>c.url==='/api/studio/session')+1);assert(afterLogin.every(c=>!Object.hasOwn(c.options.headers,'x-amp-password')));assert(p.calls.every(c=>!c.url.includes('pairing-code')&&!c.url.includes('ticket=')));
 const refreshed=page(true);await refreshed.settle();assert.equal(refreshed.get('access-panel').open,false);assert(refreshed.calls.every(c=>!Object.hasOwn(c.options.headers,'x-amp-password')));
 await p.get('sign-out').onclick();assert.equal(p.get('access-panel').open,true);assert.match(p.get('message').textContent,/Signed out/);
});
test('structured server failure remains actionable after successful authentication',async()=>{
 const p=page(true);await p.settle();p.setFail();await p.get('navigation').children.find(b=>b.dataset.module==='cast').onclick();await p.settle();assert.equal(p.get('message').textContent,'Saved playlists are busy. Wait a moment and retry.');assert.equal(p.get('access-panel').open,false);
});

test('selecting an empty audio file gives repair guidance instead of starting silent playback',async()=>{
 const p=page(true,true);await p.settle();
 const button=songItems(p).find(n=>n.textContent==='Play');assert(button);await button.onclick();await p.settle();
 assert.match(p.get('message').textContent,/audio file is empty.*repair/i);
 assert(p.calls.some(c=>c.url==='/api/player/audio?library_id=fixture-library&path=empty.wav'&&c.options.method==='HEAD'));
 assert.equal(p.get('player-audio').src,undefined);
 assert.equal(p.get('access-panel').open,false);
});

test('Library Play and Queue honor Server speakers with stable paths and explicit Stop',async()=>{
 const p=page(true);await p.settle();p.get('player-output').value='server';p.get('player-output').onchange();assert.equal(p.get('remote-output').value,'server');
 const buttons=songItems(p);
 await buttons.find(b=>b.textContent==='Play').onclick();
 const play=p.calls.find(c=>c.url==='/api/player/play');assert.deepEqual(JSON.parse(play.options.body),{library_id:'fixture-library',tracks:['artist/song.wav'],server_speakers:true});assert.equal(p.get('player-audio').played,undefined);
 await buttons.find(b=>b.textContent==='Add to queue').onclick();const queue=p.calls.find(c=>c.url==='/api/player/queue');assert.deepEqual(JSON.parse(queue.options.body),{library_id:'fixture-library',tracks:['artist/song.wav']});
 await p.get('player-server-stop').onclick();assert(p.calls.some(c=>c.url==='/api/stop'));assert.equal(p.get('message').textContent,'Server playback stopped.');
});

test('This device saved playlist streams privately without changing the global station',async()=>{
 const p=page(true);await p.settle();p.get('player-output').value='device';p.get('player-playlist').value='normal_fixture';await p.get('player-playlist-start').onclick();assert(p.calls.some(c=>c.url==='/api/player/playlist?library_id=fixture-library&playlist_id=normal_fixture'));assert(!p.calls.some(c=>c.url==='/api/player/play'||c.url==='/api/stop'));assert.equal(p.get('player-audio').played,true);assert.equal(p.get('player-audio').src,'/api/player/audio?library_id=fixture-library&path=artist%2Fsong.wav');assert.equal(p.get('queue').children.length,1);
});

test('Google Cast starts selected speakers and stops one without changing the source',async()=>{
 const p=page(true,false,true);await p.settle();assert.equal(p.get('google-cast-panel').hidden,false);
 await p.get('google-cast-find').onclick();
 const [kitchen,office]=p.get('google-cast-device').options;
 assert.equal(kitchen.textContent,'Generated kitchen speaker · Google');
 kitchen.selected=office.selected=true;
 await p.get('google-cast-start').onclick();
 assert.deepEqual(p.calls.filter(c=>c.url==='/api/google-cast/start').map(c=>JSON.parse(c.options.body)),[{device_id:'speaker-fixture'},{device_id:'office-fixture'}]);
 assert.match(p.get('message').textContent,/Connecting to the selected speakers/);
 assert(!p.calls.some(c=>c.url==='/api/google-cast/status'||c.url==='/api/status'));
 office.selected=false;
 await p.get('google-cast-stop').onclick();
 assert.deepEqual(p.calls.filter(c=>c.url.startsWith('/api/google-cast/stop')).map(c=>c.url),['/api/google-cast/stop/speaker-fixture']);
 assert(!p.calls.some(c=>c.url==='/api/player/play'||c.url==='/api/start'||c.url==='/api/stop'));
 assert.equal(p.get('player-audio').played,undefined);assert.equal(p.get('station-audio').played,undefined);
 assert(p.calls.every(c=>!c.url.includes('stream/')&&!c.url.includes('password=')));
});

test('the server speaker picker can mix Google and DLNA without dropping the first speaker on an error',async()=>{
 const p=page(true,false,true,false,'',false,'',true);
 await p.settle();
 await p.get('google-cast-find').onclick();
 const [kitchen,office,den]=p.get('google-cast-device').options;
 assert.equal(den.textContent,'Generated den speaker · DLNA');
 kitchen.selected=den.selected=true;
 await p.get('google-cast-start').onclick();
 assert(p.calls.some(c=>c.url==='/api/dlna/start/dlna-test'));
 assert(p.calls.some(c=>c.url==='/api/google-cast/start'));
 assert.match(p.get('message').textContent,/Generated den speaker.*Speaker unavailable/);
 assert(!p.calls.some(c=>c.url.startsWith('/api/google-cast/stop')));
 kitchen.selected=false;
 await p.get('google-cast-stop').onclick();
 assert(p.calls.some(c=>c.url==='/api/dlna/stop/dlna-test'));
 assert(!p.calls.some(c=>c.url==='/api/stop'||c.url.startsWith('/api/google-cast/stop')));
});
test('Cast Broadcast playlist always targets server even while Player chooses this device',async()=>{
 const p=page(true);await p.settle();p.get('player-output').value='device';p.get('station-playlist').value='smart_RnB';await p.get('station-start').onclick();
 const request=p.calls.find(c=>c.url==='/api/player/play');assert.deepEqual(JSON.parse(request.options.body),{library_id:'fixture-library',playlist_id:'smart_RnB',shuffle:false,server_speakers:false});assert.equal(p.get('player-output').value,'device');assert.equal(p.get('player-audio').played,undefined);assert(!p.calls.some(c=>c.url.startsWith('/api/player/playlist?')));
});

test('Cast Broadcast preserves existing physical server speakers while Player remains local',async()=>{
 const p=page(true,false,false,true);await p.settle();p.get('player-output').value='device';p.get('station-playlist').value='smart_RnB';await p.get('station-start').onclick();assert.equal(JSON.parse(p.calls.find(c=>c.url==='/api/player/play').options.body).server_speakers,true);assert.equal(p.get('player-audio').played,undefined);
});

{
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
const source=fs.readFileSync(__dirname+'/studio.js','utf8');
function client(fetch,extra={}){let signIns=0;const context={fetch,AbortController,setTimeout,clearTimeout,Date,Error,signInRequired(){signIns++;},...extra};vm.createContext(context);vm.runInContext(source.slice(source.indexOf('function catalogAbort('),source.indexOf('async function audioURL(')),context);return {api:context.api,signIns:()=>signIns};}
function response(status,data,retryAfter='0'){return {status,ok:status>=200&&status<300,headers:{get:name=>name==='Retry-After'?retryAfter:null},text:async()=>JSON.stringify(data),json:async()=>data};}
test('catalog contention is reported after one request with no automatic retry',async()=>{let calls=0;const c=client(async()=>{calls++;return response(503,{error:'Cannot read playlists',code:'catalog_busy'});});await assert.rejects(c.api('studio/playlists'),/Cannot read playlists/);assert.equal(calls,1);});
test('POST, other GETs, unauthorized, permanent errors and network errors are never retried',async()=>{for(const [path,body,status,data] of [['studio/playlists',{name:'draft'},503,{code:'catalog_busy',error:'Cannot read playlists'}],['studio/bootstrap',undefined,503,{code:'catalog_busy',error:'Cannot read playlists'}],['studio/playlists',undefined,401,{}],['studio/playlists',undefined,503,{code:'playlist_read_failed',kind:'parse',error:'Cannot read playlists'}],['studio/playlists',undefined,409,{error:'Conflict'}]]){let calls=0;const c=client(async()=>{calls++;return response(status,data);});await assert.rejects(c.api(path,body));assert.equal(calls,1);assert.equal(c.signIns(),status===401?1:0);}let calls=0;const c=client(async()=>{calls++;throw Error('private connection details');});await assert.rejects(c.api('studio/playlists'),/private connection details/);assert.equal(calls,1);});
test('abort cancels in-flight GET without another request or sign-in',async()=>{const controller=new AbortController();let calls=0;const c=client(async(url,options)=>{calls++;return new Promise((resolve,reject)=>options.signal.addEventListener('abort',()=>{const e=Error('cancelled');e.name='AbortError';reject(e);},{once:true}));});const request=c.api('studio/playlists',undefined,undefined,{signal:controller.signal});setTimeout(()=>controller.abort(),20);await assert.rejects(request,e=>e.name==='AbortError');assert.equal(calls,1);assert.equal(c.signIns(),0);});
test('an already aborted read makes no request and elapsed budget prevents another retry',async()=>{const controller=new AbortController();controller.abort();let calls=0;let c=client(async()=>{calls++;return response(200,{});});await assert.rejects(c.api('studio/playlists',undefined,undefined,{signal:controller.signal}),e=>e.name==='AbortError');assert.equal(calls,0);let now=0;c=client(async()=>{calls++;now=11950;return response(503,{code:'catalog_busy',error:'Cannot read playlists'},'1');},{Date:{now:()=>now}});await assert.rejects(c.api('studio/playlists'),/Cannot read playlists/);assert.equal(calls,1);});
test('total deadline aborts a hung catalog fetch instead of leaving retries alive',async()=>{let calls=0;const c=client(async(url,options)=>{calls++;return new Promise((resolve,reject)=>options.signal.addEventListener('abort',()=>reject(Error('aborted')),{once:true}));},{setTimeout:(fn,ms)=>setTimeout(fn,ms===12000?20:ms)});await assert.rejects(c.api('studio/playlists'),/timed out; no retry/);assert.equal(calls,1);});

test('catalog deadline also covers a response body that never finishes',async()=>{let calls=0;const c=client(async(url,options)=>{calls++;return {status:200,ok:true,json:()=>new Promise((resolve,reject)=>options.signal.addEventListener('abort',()=>reject(Error('aborted body')),{once:true}))};},{setTimeout:(fn,ms)=>setTimeout(fn,ms===12000?20:ms)});await assert.rejects(c.api('studio/playlists'),/timed out; no retry/);assert.equal(calls,1);});

}

test('manager defaults to persistent server speakers and keeps explicit browser output',async()=>{
 const p=page(true,false,false,false,'?amp_output=server',true);await p.settle();
 assert.equal(p.get('player-output').value,'server');
 assert.equal(p.get('remote-output').value,'server');
 assert.match(p.get('player-output-label').textContent,/server speakers/);
 const play=songItems(p).find(b=>b.textContent==='Play');
 await play.onclick();
 assert.equal(JSON.parse(p.calls.find(c=>c.url==='/api/player/play').options.body).server_speakers,true);
 assert.equal(p.get('player-audio').played,undefined);
 p.get('remote-output').value='device';p.get('remote-output').onchange();
 assert.equal(p.get('player-output').value,'device');
 const unsupported=page(true,false,false,false,'?amp_output=server');await unsupported.settle();
 assert.notEqual(unsupported.get('player-output').value,'server');
 const cast=page(true,false,false,false,'?amp_output=server',true);await cast.settle();
 cast.get('station-playlist').value='smart_fixture';
 await cast.get('station-start').onclick();
 assert.equal(JSON.parse(cast.calls.find(c=>c.url==='/api/player/play').options.body).server_speakers,true);
});

test('source control intent overrides browser selection without changing current audio or posting playback',async()=>{const p=page(true,false,false,false,'?control=source',true);await p.settle();assert.equal(p.get('player-output').value,'server');assert.equal(p.get('remote-output').value,'server');assert.match(p.get('player-output-label').textContent,/Remote source controls: server player/);assert.match(p.get('output-help').textContent,/existing browser audio/);assert.equal(p.get('player-audio').src,'existing-browser-track');assert.equal(p.get('player-audio').paused,false);assert.equal(p.get('player-audio').played,undefined);assert.equal(p.get('player-audio').pauseCalls,undefined);assert.equal(p.get('station-audio').played,undefined);assert.equal(p.calls.filter(c=>c.options.method==='POST').length,0);const play=songItems(p).find(b=>b.textContent==='Play');await play.onclick();assert(p.calls.some(c=>c.url==='/api/player/play'));assert.equal(p.get('player-audio').played,undefined);const ordinary=page(true);await ordinary.settle();assert.notEqual(ordinary.get('player-output').value,'server');});

test('Stop source is authenticated, explicitly stops the real source and keeps browser audio',async()=>{const p=page(true,false,false,false,'?control=source',true);await p.settle();assert.equal(p.get('remote-source-stop').hidden,false);assert.equal(p.get('remote-source-stop').disabled,false);assert.equal(p.calls.filter(c=>c.options.method==='POST').length,0);await p.get('remote-source-stop').onclick();const stops=p.calls.filter(c=>c.url==='/api/stop');assert.equal(stops.length,1);assert.equal(stops[0].options.method,'POST');assert.equal(p.get('player-audio').src,'existing-browser-track');assert.equal(p.get('player-audio').paused,false);assert.equal(p.get('player-audio').pauseCalls,undefined);assert.equal(p.get('player-audio').played,undefined);const ordinary=page(true);await ordinary.settle();assert.equal(ordinary.get('remote-source-stop').hidden,true);const signedOut=page(false,false,false,false,'?control=source',true);await signedOut.settle();assert.equal(signedOut.get('remote-source-stop').disabled,true);await signedOut.get('remote-source-stop').onclick();assert.equal(signedOut.calls.filter(c=>c.url==='/api/stop').length,0);});

test('live metadata disconnect preserves browser audio, disables source controls and does not query another route',async()=>{const p=page(true,false,false,false,'?control=source');await p.settle();const audio=p.get('player-audio'),pauses=audio.pauseCalls||0,requests=p.calls.length;p.stream.active=false;p.stream.callbacks.disconnected('Disconnected');await p.settle();assert.equal(audio.src,'existing-browser-track');assert.equal(audio.pauseCalls||0,pauses);assert.equal(p.get('remote-source-stop').disabled,true);assert.equal(p.calls.length,requests);await p.get('remote-source-stop').onclick();assert.equal(p.calls.length,requests);assert.match(p.get('message').textContent,/Disconnected/);assert(!p.calls.some(c=>c.url==='/api/status'));});


test('server mix flags use the pushed identity and explicit exports leave playback alone',async()=>{
 const p=page(true);await p.settle();
 const report={ready:true,last_id:'mix-1',outgoing:'First <song>',incoming:'Second song',flagged_count:0,flagged:false};
 p.stream.callbacks.snapshot({mix_report:report});await p.settle();
 assert.equal(p.get('mix-report-flag').disabled,false);assert.equal(p.get('mix-report-json').disabled,true);
 assert.match(p.get('mix-report-status').textContent,/First <song> → Second song/);
 p.get('mix-report-reason').value='beats_off';await p.get('mix-report-flag').onclick();
 const flag=p.calls.find(call=>call.url==='/api/mix-reports/flag');assert.deepEqual(JSON.parse(flag.options.body),{id:'mix-1',reason:'beats_off'});
 report.flagged=true;report.flagged_count=1;p.stream.callbacks.snapshot({mix_report:report});await p.settle();
 assert.equal(p.get('mix-report-json').disabled,false);assert.match(p.get('mix-report-status').textContent,/Flagged/);
 await p.get('mix-report-json').onclick();assert.equal(p.downloads.children.at(-1).download,'flagged-mixes.json');assert.equal(p.downloads.children.at(-1).clicked,true);
 assert(!p.calls.some(call=>['/api/player/play','/api/stop','/api/start'].includes(call.url)));
 const count=p.calls.length;p.stream.active=false;p.stream.callbacks.disconnected('Disconnected');await p.settle();
 assert.equal(p.get('mix-report-flag').disabled,true);assert.equal(p.get('mix-report-json').disabled,true);
 await p.get('mix-report-flag').onclick();await p.get('mix-report-json').onclick();assert.equal(p.calls.length,count);
});

test('missing or failed report storage disables report actions instead of choosing another source',async()=>{
 const p=page(true);await p.settle();p.stream.callbacks.snapshot({});await p.settle();assert.equal(p.get('mix-report-flag').disabled,true);
 const count=p.calls.length;p.stream.callbacks.snapshot({mix_report:{ready:true,last_id:'mix',flagged_count:1,error:'History unavailable'}});await p.settle();
 assert.equal(p.get('mix-report-flag').disabled,true);assert.equal(p.get('mix-report-csv').disabled,true);assert.match(p.get('mix-report-status').textContent,/History unavailable/);assert.equal(p.calls.length,count);
});

test('pushed playback updates the title without a status request',async()=>{
 const p=page(true,false,false,false,'?control=source',true);
 await p.settle();
 const requests=p.calls.length;
 p.stream.callbacks.snapshot({
   server_id:'server',station_id:'station',running:true,source:'player_queue',listeners:1,
   now_playing:'Generated live song'
 });
 await p.settle();
 assert.equal(p.get('player-title').textContent,'Generated live song');
 assert.equal(p.calls.length,requests);
 assert.equal(p.get('player-audio').src,'existing-browser-track');
 assert.equal(p.get('player-audio').pauseCalls,undefined);
});

test('directory uses safe text, opens separately and never fetches a device page',async()=>{
 const p=page(true);
 await p.settle();
 await p.get('find-pages').onclick();
 const link=p.get('network-pages').children[0].children[0];
 assert.equal(link.href,'http://192.168.1.23:8080/');
 assert.equal(link.rel,'noopener noreferrer');
 assert.equal(link.target,'_blank');
 assert.match(link.textContent,/^<Printer>/);
 assert(!p.calls.some(call=>call.url===link.href));
});
