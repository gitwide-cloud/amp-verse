'use strict';
(() => {
const $=id=>document.getElementById(id), state={signedIn:false,serverQueueRunning:false,playerStarting:false,serverSpeakers:false,tracks:[],offset:0,total:0,limit:40,queue:[],draft:[],playlistEdit:null,playlistSaving:false,ticket:'',ticketUntil:0,bootstrap:null,lab:null,revision:null,prep:{},decks:[],context:null,preview:null};
let statusStream,djRequests=null;
async function openDjRequests(){if(!djRequests)djRequests=new globalThis.AmpDjRequests({input:$('dj-requests-search'),results:$('dj-requests-results'),status:$('dj-requests-status'),refresh:$('dj-requests-refresh'),target:$('dj-requests-host'),search:q=>api('studio/tracks?q='+encodeURIComponent(q)+'&limit=25'),host:()=>{requireServerEvents();return api('station/requests');},request:body=>{requireServerEvents();return api('station/requests',body);}});await djRequests.open();}
const pendingWaves=new Map(),pendingExports=new Map();let updateInitialized=false,updateReading=false,updateQueued=false;
function requireServerEvents(){if(!statusStream?.active)throw Error('Disconnected: connect live updates before controlling this server.');}
function setServerAccess(ready){if(!ready)djRequests?.close();state.reportAccess=ready;renderMixReports(state.liveStatus);for(const id of ['remote-source-stop','player-server-stop','station-start','station-stop','listen','google-cast-start','google-cast-stop','analysis-control','server-update'])$(id).disabled=!ready;$('library-reload').disabled=!statusStream?.active;if(ready&&djRequests&&location.hash==='#dj')run(openDjRequests)();}
const CAST_IDENTITY_PANELS=['player','station'];
function castIdentity(s){
 const c=s?.casting, outputs=c?.outputs;
 if(c?.version!==1||!s.server_id||!s.station_id||c.owner_server_id!==s.server_id||c.owner_station_id!==s.station_id)return null;
 const active=s.running&&Array.isArray(outputs)?outputs.filter(o=>['google_cast','dlna'].includes(o.protocol)&&o.confirmed_active===true&&o.controller_active===true&&o.state==='playing'):[];
 const source=[c.host_label,c.source_label].filter(Boolean).join(' · ')||'Server source';
 return {text:source+' → '+(active.length?active.map(o=>o.receiver_name||'Google speaker').join(', '):'No active cast'),badges:active.map(o=>({protocol:o.protocol==='google_cast'?'Google':'DLNA',receiver:o.receiver_name||'Speaker'})),active:active.length>0,target:c.control_target==='player'?'player':c.control_target==='station'?'cast':null};
}
function renderCastIdentity(s){
 const info=castIdentity(s);
 for(const prefix of CAST_IDENTITY_PANELS){
  const text=$(prefix+'-cast-route'),badge=$(prefix+'-cast-badge'),control=$(prefix+'-cast-control');
  text.textContent=info?.text||'Cast status unavailable';badge.hidden=!info?.active;
  badge.replaceChildren(...(info?.badges||[]).map(output=>{const item=document.createElement('span');item.className='cast-active';item.textContent='● '+output.protocol+' · '+output.receiver+' · Playing';return item;}));
  control.hidden=!info?.target||!s?.running;
  if(info?.target){control.href=info.target==='player'?'/?control=source#player':'/#cast';control.textContent=info.target==='cast'?'Control source · Server ↗':'Control source · Player ↗';}else control.removeAttribute('href');
 }
}
const modules=['Player','Library','DJ','Lab','Podcasts','Cast','Devices','Add-ons'];
function node(tag,text,cls){const n=document.createElement(tag);if(text!==undefined)n.textContent=text;if(cls)n.className=cls;return n;}
function message(text,error=false){$('message').textContent=text;$('message').classList.toggle('error',error);}
function run(fn){return async e=>{try{await fn(e);}catch(err){message(err.message||String(err),true);}};}
function signInRequired(){state.signedIn=false;$('remote-source-stop').disabled=true;$('connection').textContent='Server online · Sign in required';$('access-panel').open=true;$('password').focus();}
function catalogAbort(){const error=Error('Request cancelled.');error.name='AbortError';return error;}
async function api(path,body,password,options={}){
 const controller=new AbortController();let expired=false;const abort=()=>controller.abort();
 if(options.signal?.aborted)controller.abort();else options.signal?.addEventListener('abort',abort,{once:true});
 const timer=setTimeout(()=>{expired=true;controller.abort();},12000);
 try{
  if(controller.signal.aborted)throw catalogAbort();
  const r=await fetch('/api/'+path,{method:body===undefined?'GET':'POST',credentials:'same-origin',redirect:'error',cache:'no-store',headers:{...(password===undefined?{}:{'x-amp-password':password}),'content-type':'application/json',...(options.headers||{})},signal:controller.signal,...(body===undefined?{}:{body:JSON.stringify(body)})});
  if(r.ok)return r.status===204?{}:await r.json();
  const text=await r.text();let detail=text;try{const data=JSON.parse(text);detail=data.error||data.message||'';}catch{}
  if(r.status===401){signInRequired();throw Error(path==='studio/session'?'Sign-in failed. Use this AMP Verse server’s saved access code.':'Sign in to this AMP Verse server. Your session expired, you signed out, or its access code changed.');}
  throw Error(detail||`Server request failed (${r.status}). Choose Refresh when ready.`);
 }catch(error){if(expired)throw Error('Server request timed out; no retry was made.');if(controller.signal.aborted)throw catalogAbort();if(error?.name==='TypeError')throw Error('Disconnected: cannot reach this server. Choose Connect to resume.');throw error;}
 finally{clearTimeout(timer);options.signal?.removeEventListener('abort',abort);}
}
async function audioURL(track){const url='/api/player/audio?library_id='+encodeURIComponent(libraryIdentity())+'&path='+encodeURIComponent(track.path);const r=await fetch(url,{method:'HEAD',credentials:'same-origin',redirect:'error',cache:'no-store'});if(r.status===401){signInRequired();throw Error('Sign in to play this server’s music.');}if(r.status===422)throw Error('This audio file is empty. Choose another track, then repair or re-import it in Library.');if(!r.ok)throw Error('This audio file is unavailable. Check the source in Library or choose another track.');return url;}
const name=t=>t.title||t.name||'Untitled song';
const seconds=n=>n!==null&&n!==undefined&&Number.isFinite(+n)?Math.floor(n/60)+':'+String(Math.floor(n%60)).padStart(2,'0'):'—';
function action(text,fn){const b=node('button',text);b.type='button';b.onclick=run(fn);return b;}
// The ☰ menu used across AMP Verse: opens over a slightly darkened page; a click outside or Escape closes it.
function menuSheet(title,subtitle,items){const root=$('menu-sheet'),panel=node('div',undefined,'menu-panel'),close=()=>{root.hidden=true;root.replaceChildren();state.menu=null;};panel.setAttribute('role','dialog');panel.setAttribute('aria-label',title);const head=node('div',undefined,'menu-head');head.append(node('strong',title));if(subtitle)head.append(node('small',subtitle));panel.append(head);const buttons=[];for(const item of items){if(item.divider)panel.append(node('hr'));const b=node('button',item.label,item.danger?'menu-item danger':'menu-item');b.type='button';if(item.aria)b.setAttribute('aria-label',item.aria);if(item.hint)b.append(node('small',item.hint));b.disabled=!!item.disabled;b.onclick=run(async()=>{close();await item.run();});buttons.push(b);panel.append(b);}root.replaceChildren(panel);root.hidden=false;root.onclick=e=>{if(e.target===root)close();};root.onkeydown=e=>{if(e.key==='Escape')close();};buttons.find(b=>!b.disabled)?.focus?.();state.menu={title,buttons,close};return state.menu;}
function menuButton(label,open){const b=node('button','☰','menu-button');b.type='button';b.setAttribute('aria-label',label);b.onclick=run(open);return b;}
function view(id){for(const s of document.querySelectorAll('.module'))s.hidden=s.id!==id;for(const b of $('navigation').children)b.setAttribute('aria-current',b.dataset.module===id?'page':'false');if(id==='dj'){createDecks();run(openDjRequests)();}else if(djRequests)djRequests.close();if(id==='cast')run(loadPlaylists)();if(id==='podcasts')run(loadPodcasts)();if(id==='devices')run(loadDevices)();history.replaceState(null,'','#'+id);const heading=$(id).querySelector?.('h1');if(heading){heading.tabIndex=-1;heading.focus({preventScroll:true});}}
for(const label of modules){const id=label.toLowerCase().replace('-','');const b=action(label,()=>view(id));b.dataset.module=id;$('navigation').append(b);}
const remoteSourceControl=new URLSearchParams(location.search).get('control')==='source';
$('remote-source-stop').hidden=!remoteSourceControl;$('remote-source-stop').disabled=true;if(remoteSourceControl)$('player-server-stop').hidden=true;
let preferServerOutput=new URLSearchParams(location.search).get('amp_output')==='server';
async function connect(signIn=false){if(signIn){await api('studio/session',{},$('password').value);$('password').value='';}state.ticketUntil=0;state.bootstrap=await api('studio/bootstrap');if(state.bootstrap.capabilities?.status_events!==1)throw Error('Unsupported server: change-driven live updates are required. Update this source.');state.signedIn=true;$('remote-source-stop').disabled=!remoteSourceControl;if(remoteSourceControl||(preferServerOutput&&state.bootstrap.capabilities?.server_output_control)){setOutput('server');preferServerOutput=false;}if(state.bootstrap.browser_session_persistent===false)$('session-note').textContent='Signed in to a temporary server. This browser will need to sign in again after this server restarts.';$('connection').textContent=state.bootstrap.password_required===false?'Connected · Trusted LAN':'Signed in';$('access-panel').hidden=state.bootstrap.password_required===false;$('access-panel').open=false;renderCapabilities();setServerAccess(Boolean(statusStream?.active));await status();readServerUpdate();await loadTracks();await loadPlaylists();loadDevices().catch(()=>{});message(remoteSourceControl?'Remote source controls connected. Browser audio continues unchanged.':'Library connected. Select a song to begin.');}
$('access').onsubmit=run(async e=>{e.preventDefault();await connect(true);});
$('sign-out').onclick=run(async()=>{await api('studio/session/logout',{});pauseOthers(null);state.signedIn=false;state.ticket='';state.ticketUntil=0;$('password').value='';signInRequired();message('Signed out of this browser.');});
function renderCapabilities(){$('google-cast-panel').hidden=!state.bootstrap?.capabilities?.google_cast_server_owned&&!state.bootstrap?.capabilities?.dlna_cast_server_owned;const list=$('addon-list');list.replaceChildren();const caps=state.bootstrap?.capabilities||{};for(const [key,value] of Object.entries(caps))list.append(node('li',key.replaceAll('_',' ')+' — '+(value===true?'Available on server':value===false?'Unavailable on server':JSON.stringify(value))));list.append(node('li','Browser DJ: two decks, cue, tempo matching, crossfade and local sampler are available in this page.'));if(!list.children.length)list.append(node('li','No capability information was returned by the server.'));}
async function loadTracks(){const data=await api('studio/tracks?q='+encodeURIComponent($('search').value)+'&offset='+state.offset+'&limit='+state.limit);state.tracks=data.tracks||[];state.total=data.total||0;$('tracks').replaceChildren();for(const t of state.tracks){const row=node('tr');const title=node('td',name(t));title.append(node('small',t.artist||t.path?.split(/[\\/]/).pop()||'Unknown artist'));title.append(node('small',t.bpm?t.bpm+' BPM':'BPM not analyzed'));row.append(title,node('td',t.album||'—'),node('td',seconds(t.duration)));const cell=node('td');cell.append(menuButton('Song options for '+name(t),()=>menuSheet(name(t),[t.artist,t.bpm?t.bpm+' BPM':''].filter(Boolean).join(' · '),[{label:'Play',run:()=>play(t)},{label:'Add to queue',run:()=>queueTrack(t)},{label:'Load on deck A',divider:true,run:()=>loadDeck(0,t)},{label:'Load on deck B',run:()=>loadDeck(1,t)},{label:'Prepare in Lab',divider:true,hint:'Trim, fades, gain',run:()=>prepare(t)},{label:'Add to playlist',hint:'Adds to the draft below',run:()=>addPlaylistTrack(t)}])));row.append(cell);$('tracks').append(row);}if(!state.tracks.length){const row=node('tr'),cell=node('td',state.total?'No songs on this page.':'No matching songs. Try a different search, or add music sources on the server.');cell.colSpan=4;row.append(cell);$('tracks').append(row);}$('library-count').textContent=state.total+' songs found';$('page').textContent=state.total?`${state.offset+1}–${Math.min(state.offset+state.limit,state.total)} of ${state.total}`:'No results';$('previous').disabled=state.offset===0;$('next').disabled=state.offset+state.limit>=state.total;}
$('search-form').onsubmit=run(async e=>{e.preventDefault();state.offset=0;await loadTracks();});$('refresh-library').onclick=run(loadTracks);$('previous').onclick=run(async()=>{state.offset=Math.max(0,state.offset-state.limit);await loadTracks();});$('next').onclick=run(async()=>{state.offset+=state.limit;await loadTracks();});
function pauseOthers(except){for(const audio of [$('player-audio'),$('station-audio'),...state.decks.map(d=>d.audio),state.preview?.audio].filter(Boolean))if(audio!==except)audio.pause();}
function serverOutput(){return $('player-output').value==='server';}
function setOutput(value){$('player-output').value=value;$('remote-output').value=value;$('player-output-label').textContent=value==='server'?(remoteSourceControl?'Remote source controls: server player':'Audio output: server speakers'):'Audio output: this browser';if(remoteSourceControl)$('output-help').textContent=value==='server'?'Controlling the source server player. Opening these controls keeps existing browser audio playing; buttons below target the server.':'Player controls now target this browser.';}
$('player-output').onchange=()=>setOutput($('player-output').value);$('remote-output').onchange=()=>setOutput($('remote-output').value);
function libraryIdentity(){if(!state.bootstrap?.library_id)throw Error('Refresh and sign in to this server library before playing.');return state.bootstrap.library_id;}
async function serverPlay(request){requireServerEvents();if(state.playerStarting)throw Error('A playback request is already being checked. Please wait.');state.playerStarting=true;message('Checking selected songs and starting playback…');try{await api('player/play',request);}finally{state.playerStarting=false;}}
async function queueTrack(t){if(state.playerStarting)throw Error('Wait for the playback request to finish before adding songs.');if(serverOutput()&&state.serverQueueRunning){await api('player/queue',{library_id:libraryIdentity(),tracks:[t.path]});message('Song added to the server queue.');}else{state.queue.push(t);renderQueue();}}
async function play(t){if(serverOutput()){await serverPlay({library_id:libraryIdentity(),tracks:[t.path,...state.queue.map(t=>t.path)],server_speakers:true});pauseOthers(null);state.queue=[];renderQueue();$('player-title').textContent=name(t);view('player');message('Playing on server speakers. Playback continues when this page closes.');await status();return;}await playHere(t);}
async function playHere(t){const a=$('player-audio');a.src=await audioURL(t);pauseOthers(a);await a.play();$('player-title').textContent=name(t);view('player');}
function renderQueue(){$('queue').replaceChildren();state.queue.forEach((t,i)=>{const li=node('li',name(t));li.append(action('Remove',()=>{state.queue.splice(i,1);renderQueue();}));$('queue').append(li);});}
$('player-audio').onended=run(async()=>{if(state.queue.length){const t=state.queue.shift();renderQueue();await play(t);}});$('clear-queue').onclick=()=>{state.queue=[];renderQueue();};
function renderDraft(){$('playlist-draft').replaceChildren();state.draft.forEach((t,i)=>{const li=node('li',name(t));if(i)li.append(action('Move up',()=>{[state.draft[i-1],state.draft[i]]=[state.draft[i],state.draft[i-1]];renderDraft();}));li.append(action('Remove',()=>{state.draft.splice(i,1);renderDraft();}));$('playlist-draft').append(li);});}
$('clear-playlist').onclick=()=>{state.draft=[];renderDraft();};$('playlist-form').onsubmit=run(async e=>{e.preventDefault();if(!state.draft.length)throw Error('Add songs to the playlist first.');await api('studio/playlists',{name:$('playlist-name').value,library_id:libraryIdentity(),track_paths:state.draft.map(t=>t.path)});message('Playlist saved.');await loadPlaylists();});
$('smart-playlist-form').onsubmit=run(async e=>{e.preventDefault();const data=await api('studio/playlists');const template=state.bootstrap?.smart_playlist_template;if(!template)throw Error('Smart Playlist creation is unavailable on this server.');const rules=JSON.parse(JSON.stringify(template));rules.name=$('smart-playlist-name').value;rules.genres=$('smart-playlist-genre').value.trim()?[$('smart-playlist-genre').value.trim()]:[];rules.style=$('smart-playlist-style').value;await api('studio/playlists',{name:rules.name,rules,revision:data.smart_revision});await loadPlaylists();message('Smart Playlist created. Select it in Player to play.');});
function leavePlaylistEditor(){
 if(state.playlistSaving){message('Wait for the playlist save to finish.',true);return false;}
 if(state.playlistEdit?.dirty&&!(typeof window.confirm==='function'&&window.confirm('Discard the unsaved changes in this playlist editor?'))){message('Unsaved playlist changes retained. Save or cancel editing before switching.');return false;}
 return true;
}
function closePlaylistEditor(){state.playlistEdit=null;$('saved-playlist-editor').hidden=true;}
function addPlaylistTrack(track){
 if(state.playlistSaving)throw Error('Wait for the playlist save to finish.');
 if(state.playlistEdit){if(state.playlistEdit.kind==='smart')throw Error('Finish editing the Smart Playlist before adding ordered songs to a normal playlist.');state.playlistEdit.paths.push(track.path);state.playlistEdit.dirty=true;renderPlaylistEntries();message('Song added to the open playlist draft. Save changes to update the server.');}
 else{state.draft.push(track);renderDraft();}
}
function renderPlaylistEntries(){
 const edit=state.playlistEdit;$('saved-playlist-entries').replaceChildren();if(!edit||edit.kind==='smart')return;
 edit.paths.forEach((path,index)=>{const track=state.tracks.find(t=>t.path===path),item=node('li',track?name(track):path.split(/[\\/]/).pop());item.style&&(item.style.overflowWrap='anywhere');item.append(node('small',path));const want=(edit.wanted||[]).find(w=>w.path===path);if(want)item.append(node('small',want.ready?`Wanted ${want.label} is in the Library now · choose Versions to switch`:`Wanted ${want.label} · waiting for the Downloader`,want.ready?'wanted-ready':'wanted-waiting'));const controls=node('div',undefined,'toolbar');
 controls.append(action('Versions',()=>openVersions(path)));
 if(index)controls.append(action('Move up',()=>{[edit.paths[index-1],edit.paths[index]]=[edit.paths[index],edit.paths[index-1]];edit.dirty=true;renderPlaylistEntries();}));
 if(index+1<edit.paths.length)controls.append(action('Move down',()=>{[edit.paths[index+1],edit.paths[index]]=[edit.paths[index],edit.paths[index+1]];edit.dirty=true;renderPlaylistEntries();}));
 controls.append(action('Remove',()=>{edit.paths.splice(index,1);edit.dirty=true;renderPlaylistEntries();}));item.append(controls);$('saved-playlist-entries').append(item);});
}
async function loadWanted(){const edit=state.playlistEdit;if(!edit||edit.kind==='smart')return;try{edit.wanted=(await api('library/playlists/'+encodeURIComponent(edit.id)+'/wanted')).entries||[];}catch{edit.wanted=[];}renderPlaylistEntries();}
async function openVersions(path){const edit=state.playlistEdit;if(!edit)return;if(edit.dirty)throw Error('Save or cancel your changes first, then switch versions.');
 const data=await api('library/versions?path='+encodeURIComponent(path)+'&playlist='+encodeURIComponent(edit.id));const song=data.song||{};
 const items=(data.options||[]).map(o=>({label:o.label+(o.current?' · playing now':'')+(o.wanted?' · wanted':''),hint:o.available?'In the Library':'Missing · send to the Downloader',danger:!o.available,disabled:o.current&&o.available,run:async()=>{
  const done=await api('library/playlists/'+encodeURIComponent(edit.id)+'/version',{path,version:o.version});
  if(done.result==='now')message(`Switched to ${o.label}. Every copy of this song in the playlist now plays it.`);
  else message(`${o.label} isn't in the Library yet. Sent to the Downloader: “${done.request?.search}”. The playlist keeps the current version until it's imported.`);
  const fresh=(await api('studio/playlists')).playlists?.find(p=>p.id===edit.id);if(fresh){edit.paths=fresh.track_paths.slice();edit.revision=JSON.parse(JSON.stringify(fresh.revision??null));edit.dirty=false;}await loadWanted();}}));
 menuSheet((song.title||'Song')+' · versions',[song.artist,'Red ones are missing'].filter(Boolean).join(' · '),items);}
function openPlaylistEditor(playlist,data){
 if(!leavePlaylistEditor())return;
 const smart=playlist.kind==='smart';let rules=null;
 if(smart){const raw=data.smart_revision?.playlists?.find(p=>p.id===playlist.id.slice(6));if(!raw)throw Error('Saved Smart rules are unavailable. Refresh the playlist list before editing.');rules=JSON.parse(JSON.stringify(raw));}
 else if(!Array.isArray(playlist.track_paths))throw Error('This server needs an update before normal playlists can be edited without losing unavailable songs.');
 state.playlistEdit={id:playlist.id,kind:smart?'smart':'normal',revision:JSON.parse(JSON.stringify(smart?data.smart_revision:playlist.revision??null)),rules,paths:smart?[]:playlist.track_paths.slice(),dirty:false};
 $('saved-playlist-editor').hidden=false;$('saved-playlist-heading').textContent='Edit '+(smart?'Smart Playlist':'playlist')+' · '+playlist.name;$('saved-playlist-name').value=playlist.name;
 $('saved-normal-fields').hidden=smart;$('saved-smart-fields').hidden=!smart;$('saved-playlist-note').textContent='Editing this saved identity. Refreshing the list does not replace your draft; a conflicting save requires an explicit reload.';
 if(smart){$('saved-playlist-genres').value=(rules.genres||[]).join('\n');$('saved-playlist-style').value=rules.style||'steady';$('saved-playlist-energy').value=rules.target_energy??'';}
 renderPlaylistEntries();$('saved-playlist-name').focus();loadWanted();
}
function renderSavedPlaylists(data){
 $('saved-playlists').replaceChildren();const lists=data.playlists||[];$('saved-playlists-status').textContent=lists.length?lists.length+' saved playlists. Choose Edit to change a saved version.':'No saved playlists yet. Create one below.';
 // One card per device: "Pedro's phone · 6 playlists". Playlists made on the server come first.
 const groups=new Map();for(const playlist of lists){const owner=playlist.owner_device?(playlist.owner_name||'Unknown device'):'';if(!groups.has(owner))groups.set(owner,[]);groups.get(owner).push(playlist);}
 const order=[...groups.keys()].sort((a,b)=>a===''?-1:b===''?1:a.localeCompare(b));
 for(const owner of order){const items=groups.get(owner),card=node('section',undefined,'playlist-device');card.append(node('h3',(owner||'This server')+' · '+items.length+(items.length===1?' playlist':' playlists')));
  for(const playlist of items){const row=node('div',undefined,'toolbar'),count=playlist.kind==='smart'?(playlist.tracks?.length||0):(playlist.track_paths?.length??playlist.tracks?.length??0);const title=node('p',playlist.name+' · '+count+' songs'+(playlist.kind==='smart'?' · Smart':''));title.style&&(title.style.overflowWrap='anywhere');row.append(title);
   if(playlist.owner_device)row.append(node('small','Only '+owner+' can change it.'));
   row.append(menuButton('Playlist options for '+playlist.name,()=>menuSheet(playlist.name,count+' songs'+(playlist.kind==='smart'?' · Smart':''),[{label:'Play',run:()=>playSavedPlaylist(playlist.id)},{label:'Edit',aria:'Edit saved playlist '+playlist.name,divider:true,disabled:!!playlist.owner_device,hint:playlist.owner_device?'Only '+owner+' can change it':'',run:()=>openPlaylistEditor(playlist,data)}])));
   card.append(row);}
  $('saved-playlists').append(card);}
}
for(const id of ['saved-playlist-name','saved-playlist-genres','saved-playlist-energy'])$(id).oninput=()=>{if(state.playlistEdit)state.playlistEdit.dirty=true;};$('saved-playlist-style').onchange=()=>{if(state.playlistEdit)state.playlistEdit.dirty=true;};
$('saved-playlists-refresh').onclick=run(loadPlaylists);
async function loadDevices(){const data=await api('library/devices');const list=data.devices||[];const chips=$('device-chips');chips.replaceChildren();$('device-detail').replaceChildren();if(!list.length){chips.append(node('p','No paired device has shared its music yet. Pair a phone or computer and turn on Music backup.'));return;}for(const d of list){const chip=node('button',undefined,'chip');chip.type='button';chip.setAttribute('role','tab');chip.append(node('strong',d.name||'Device'),node('small',`${d.backed_up||0} backed up · ${d.playlists||0} playlist${d.playlists===1?'':'s'}${d.waiting?` · ${d.waiting} waiting`:''}`));chip.onclick=run(async()=>{for(const c of chips.children)c.setAttribute('aria-selected',String(c===chip));await showDevice(d);});chips.append(chip);}}
async function showDevice(d){const data=await api('library/devices/'+encodeURIComponent(d.device_id)+'/songs?view=backup&limit=200');const box=$('device-detail');box.replaceChildren();box.append(node('h3',d.name||'Device'),node('p',`${d.backed_up||0} songs backed up on the server · ${d.waiting||0} waiting to back up from this device`));if((data.playlists||[]).length){const pl=node('ul',undefined,'device-playlists');for(const p of data.playlists)pl.append(node('li',`${p.name} · ${p.songs} song${p.songs===1?'':'s'}`));box.append(node('h4','Playlists'),pl);}const songs=node('ul',undefined,'device-songs');for(const s of data.songs||[]){const li=node('li');li.append(node('strong',s.title||'Untitled'),node('small',[s.artist,s.server_path].filter(Boolean).join(' · ')));songs.append(li);}if(!(data.songs||[]).length)songs.append(node('li','Nothing from this device is on the server yet.'));box.append(node('h4',data.total>(data.songs||[]).length?`Backed up · showing ${(data.songs||[]).length} of ${data.total}`:'Backed up'),songs);}
$('saved-playlist-cancel').onclick=()=>{if(leavePlaylistEditor())closePlaylistEditor();};
$('saved-playlist-new').onclick=()=>{if(leavePlaylistEditor()){closePlaylistEditor();$('playlist-create').open=true;$('playlist-name').focus();}};
$('saved-playlist-reload').onclick=run(async()=>{const id=state.playlistEdit?.id;if(!id||!leavePlaylistEditor())return;const data=await api('studio/playlists'),saved=(data.playlists||[]).find(p=>p.id===id);if(!saved)throw Error('This saved playlist is no longer available. Your draft was retained.');state.playlistEdit.dirty=false;openPlaylistEditor(saved,data);});
function savedPlaylistPayload(edit){
 const payload={id:edit.id,name:$('saved-playlist-name').value,revision:edit.revision};
 if(edit.kind==='smart'){payload.rules=JSON.parse(JSON.stringify(edit.rules));payload.rules.name=payload.name;payload.rules.genres=$('saved-playlist-genres').value.split(/\r?\n/).map(g=>g.trim()).filter(Boolean);payload.rules.style=$('saved-playlist-style').value;const raw=String($('saved-playlist-energy').value).trim();payload.rules.target_energy=raw===''?null:Number(raw);if(raw!==''&&(!Number.isFinite(payload.rules.target_energy)||payload.rules.target_energy<1||payload.rules.target_energy>10))throw Error('Target energy must be 1–10, or blank for automatic energy.');}
 else{payload.library_id=libraryIdentity();payload.track_paths=edit.paths.slice();}
 return payload;
}
$('saved-playlist-review-songs').onclick=run(async()=>{
 const edit=state.playlistEdit;
 if(edit?.kind!=='smart'||state.playlistSaving)return;
 const payload=savedPlaylistPayload(edit);
 const change=await api('studio/playlists',{...payload,review_membership:true});
 if(state.playlistEdit!==edit)return;
 if(!Array.isArray(change.curated_tracks))throw Error('Song list review needs a server update.');
 const lines=[change.added+' to add · '+change.removed+' to remove',
  ...(change.examples||[]).map(item=>(item.add?'Add · ':'Remove · ')+item.title)];
 if(window.confirm(lines.join('\n')+'\n\nApply this song list when you save?')){
  edit.rules.curated_tracks=change.curated_tracks;
  edit.dirty=true;
  message('Song list reviewed. Save changes to keep it.');
 }
});
$('saved-playlist-form').onsubmit=run(async event=>{
 event.preventDefault();const edit=state.playlistEdit;if(!edit||state.playlistSaving)return;
 const payload=savedPlaylistPayload(edit);
 state.playlistSaving=true;const fields=[...($('saved-playlist-form').querySelectorAll?.('input,select,textarea,button')||[])];for(const field of fields)field.disabled=true;
 try{await api('studio/playlists',payload);closePlaylistEditor();message('Saved playlist updated. Playback was not changed.');try{await loadPlaylists();}catch{message('Saved playlist updated. Refresh the saved list when the connection is available.');}}
 finally{state.playlistSaving=false;for(const field of fields)field.disabled=false;}
});
async function context(){if(!state.context)state.context=new (window.AudioContext||window.webkitAudioContext)();for(const d of state.decks){if(d.source)continue;d.source=state.context.createMediaElementSource(d.audio);d.gain=state.context.createGain();d.source.connect(d.gain).connect(state.context.destination);}crossfade();await state.context.resume();return state.context;}
function crossfade(){const x=+$('crossfader').value;state.decks.forEach((d,i)=>{if(d.gain)d.gain.gain.setTargetAtTime(i?Math.sin(x*Math.PI/2):Math.cos(x*Math.PI/2),state.context.currentTime,.015);});}
$('crossfader').oninput=crossfade;
function createDecks(){if(state.decks.length)return;for(let i=0;i<2;i++){const letter=i?'B':'A',panel=node('div',undefined,'deck deck-'+letter.toLowerCase()),audio=document.createElement('audio');audio.preload='none';audio.preservesPitch=true;const title=node('p','Load a Library song to deck '+letter,'display'),wave=document.createElement('canvas');wave.width=1000;wave.height=120;wave.setAttribute('aria-label','Deck '+letter+' waveform');const info=node('p','Stopped'),controls=node('div',undefined,'toolbar'),seek=document.createElement('input');seek.type='range';seek.min=0;seek.max=100;seek.value=0;seek.step='.01';seek.setAttribute('aria-label','Deck '+letter+' position');const speed=document.createElement('input');speed.type='range';speed.min=.75;speed.max=1.25;speed.step=.001;speed.value=1;speed.setAttribute('aria-label','Deck '+letter+' tempo');const d={audio,title,wave,info,seek,speed,cue:0,track:null};state.decks.push(d);controls.append(action('Play / pause',async()=>{if(!d.track)throw Error('Load a song from Library first.');await context();$('player-audio').pause();$('station-audio').pause();audio.paused?await audio.play():audio.pause();}),action('Set cue',()=>{d.cue=audio.currentTime;message('Deck '+letter+' cue set at '+seconds(d.cue));}),action('Cue',()=>{audio.pause();audio.currentTime=d.cue;}),action('Sync tempo',()=>{const other=state.decks[1-i];if(!d.track?.bpm||!other?.track?.bpm)throw Error('Both tracks need analyzed BPM to sync tempo.');const rate=other.track.bpm*other.audio.playbackRate/d.track.bpm;if(rate<.75||rate>1.25)throw Error('Tempo difference exceeds the ±25% range.');audio.playbackRate=rate;speed.value=rate;message('Deck '+letter+' tempo matched. Align the beat manually.');}));speed.oninput=()=>{audio.playbackRate=+speed.value;};seek.oninput=()=>{audio.currentTime=+seek.value;};wave.onclick=e=>{if(Number.isFinite(audio.duration)){const rect=wave.getBoundingClientRect();audio.currentTime=Math.max(0,Math.min(audio.duration,(e.clientX-rect.left)/rect.width*audio.duration));}};wave.onwheel=e=>{if(Number.isFinite(audio.duration)){e.preventDefault();audio.currentTime=Math.max(0,Math.min(audio.duration,audio.currentTime+(e.deltaY>0?1:-1)));}};audio.ontimeupdate=()=>{seek.max=Number.isFinite(audio.duration)?audio.duration:100;seek.value=audio.currentTime;info.textContent=(audio.paused?'Paused':'Playing')+' · '+seconds(audio.currentTime)+' / '+seconds(audio.duration)+' · '+Math.round(audio.playbackRate*1000)/10+'%';};audio.onerror=()=>message('Deck '+letter+' audio could not be loaded. Reconnect and reload the track.',true);const label=node('label','Tempo ±25%');label.append(speed);panel.append(node('h2','DECK '+letter),title,wave,info,seek,controls,label);$('decks').append(panel);}createPads();}
async function loadDeck(i,t){requireServerEvents();createDecks();const d=state.decks[i];d.audio.pause();d.audio.src=await audioURL(t);d.track=t;d.cue=Number(t.cue_in)||0;d.audio.onloadedmetadata=()=>{d.audio.currentTime=d.cue;};d.title.textContent=name(t)+' · '+(t.bpm?t.bpm+' BPM':'BPM unavailable');waveform(t,d.wave).catch(e=>message(e.message,true));view('dj');message('Loaded deck '+(i?'B':'A')+'. Press Play when ready.');}
async function waveform(t,canvas){requireServerEvents();const job={track:t,canvas,token:{},reading:false,dirty:false};canvas.waveToken=job.token;pendingWaves.set(canvas,job);await checkWave(job);}
async function checkWave(job){if(job.canvas.waveToken!==job.token){if(pendingWaves.get(job.canvas)===job)pendingWaves.delete(job.canvas);return;}if(job.reading){job.dirty=true;return;}job.reading=true;
 try{const data=await api('studio/tracks/'+encodeURIComponent(job.track.id)+'/waveform');if(job.canvas.waveToken!==job.token)return;const ctx=job.canvas.getContext('2d');ctx.clearRect(0,0,job.canvas.width,job.canvas.height);if(data.duration&&state.lab?.id===job.track.id&&!+$('trim-end').value)$('trim-end').value=data.duration;
  if(data.state==='ready'&&data.peaks?.length){ctx.strokeStyle='#9dc8bd';ctx.beginPath();data.peaks.forEach((p,i)=>{const x=i/data.peaks.length*job.canvas.width,v=(typeof p==='number'?Math.abs(p):Math.max(...p.map(Math.abs)))*55;ctx.moveTo(x,60-v);ctx.lineTo(x,60+v);});ctx.stroke();pendingWaves.delete(job.canvas);}
  else{ctx.fillStyle='#c0c3c7';ctx.font='20px sans-serif';ctx.fillText(data.state==='error'?'Waveform unavailable: '+(data.error||'decode failed'):'Waveform preparing · waiting for its completion event',15,65);if(data.state==='error')pendingWaves.delete(job.canvas);}
 }finally{job.reading=false;if(job.dirty&&pendingWaves.get(job.canvas)===job&&statusStream?.active){job.dirty=false;checkWave(job).catch(e=>message(e.message,true));}}
}
async function checkExport(job){if(job.reading){job.dirty=true;return;}job.reading=true;try{const data=await api('studio/exports/'+encodeURIComponent(job.id));if(data.state==='failed'||data.state==='error'){pendingExports.delete(job.id);throw Error(data.error||'Export failed');}if(data.url){const url=new URL(data.url,location.href||location.origin);if(url.origin!==location.origin||!url.pathname.startsWith('/api/studio/exports/'))throw Error('Export left this server authority');const a=node('a','Download exported MP3 · 256 kbps');a.href=url.pathname;a.download='';$('message').replaceChildren(a);pendingExports.delete(job.id);}}finally{job.reading=false;if(job.dirty&&pendingExports.get(job.id)===job&&statusStream?.active){job.dirty=false;checkExport(job).catch(e=>message(e.message,true));}}}
function refreshTasks(){if(!state.signedIn||!statusStream?.active)return;for(const job of pendingWaves.values())checkWave(job).catch(e=>message(e.message,true));for(const job of pendingExports.values())checkExport(job).catch(e=>message(e.message,true));}
async function metadata(audio,url){await new Promise((resolve,reject)=>{let timer;const cleanup=()=>{clearTimeout(timer);audio.onloadedmetadata=null;audio.onerror=null;};audio.onloadedmetadata=()=>{cleanup();resolve();};audio.onerror=()=>{cleanup();reject(Error('Audio metadata unavailable.'));};timer=setTimeout(()=>{cleanup();reject(Error('Audio metadata timed out. Check the source is available.'));},15000);audio.preload='metadata';audio.src=url;if(audio.readyState>=1){cleanup();resolve();}else audio.load();});return audio.duration;}
function createPads(){for(let i=0;i<9;i++){const holder=node('div',undefined,'pad'),a=new Audio(),b=action('Pad '+(i+1),async()=>{if(!a.src)throw Error('Choose a sample file for this pad.');a.currentTime=0;await a.play();}),input=document.createElement('input');input.type='file';input.accept='audio/*';input.setAttribute('aria-label','Sample file for pad '+(i+1));let url;input.onchange=()=>{a.pause();if(url)URL.revokeObjectURL(url);if(input.files[0]){url=URL.createObjectURL(input.files[0]);a.src=url;b.textContent=(i+1)+' · '+input.files[0].name;}};holder.append(b,input);$('pads').append(holder);}}
async function prepare(t){requireServerEvents();if(state.lab&&state.lab.id!==t.id&&!window.confirm('Replace the current Lab edit with another track?'))return;const data=await api('studio/tracks/'+encodeURIComponent(t.id)+'/preparation');state.lab=t;state.prep=data.preparation||{};state.revision=data.revision;$('lab-title').textContent=name(t);$('trim-start').value=state.prep.cue_in||0;$('trim-end').value=state.prep.cue_out||t.duration||0;$('fade-in').value=0;$('fade-out').value=0;$('gain-db').value=0;$('normalize').checked=false;view('lab');waveform(t,$('lab-wave')).catch(e=>message(e.message,true));if(!+$('trim-end').value){const probe=new Audio();try{const duration=await metadata(probe,await audioURL(t));if(state.lab?.id===t.id&&Number.isFinite(duration)&&!+$('trim-end').value)$('trim-end').value=duration;}finally{probe.removeAttribute('src');probe.load();}}}
function edit(){if(!state.lab)throw Error('Choose a Library track to prepare first.');const n=id=>+$(id).value;const x={start:n('trim-start'),end:n('trim-end'),fade_in:n('fade-in'),fade_out:n('fade-out'),gain_db:n('gain-db'),normalize:$('normalize').checked};if(!Object.values(x).every(v=>typeof v==='boolean'||Number.isFinite(v))||x.start<0||x.end<=x.start||x.fade_in<0||x.fade_out<0||x.fade_in+x.fade_out>x.end-x.start||x.gain_db< -60||x.gain_db>24)throw Error('Use a valid trim range, fades shorter than the clip, and gain from −60 to +24 dB.');return x;}
$('lab-preview').onclick=run(async()=>{const e=edit();if(state.preview)state.preview.audio.pause();const c=await context(),a=new Audio(),source=c.createMediaElementSource(a),gain=c.createGain();source.connect(gain).connect(c.destination);state.preview={audio:a,gain};pauseOthers(a);await metadata(a,await audioURL(state.lab));a.currentTime=e.start;gain.gain.value=0;await a.play();const start=c.currentTime,length=e.end-e.start,level=10**(e.gain_db/20);gain.gain.setValueAtTime(e.fade_in?0:level,start);if(e.fade_in)gain.gain.linearRampToValueAtTime(level,start+e.fade_in);gain.gain.setValueAtTime(level,start+length-e.fade_out);if(e.fade_out)gain.gain.linearRampToValueAtTime(0,start+length);a.ontimeupdate=()=>{if(a.currentTime>=e.end)a.pause();};message('Previewing trim, fades and gain.');});$('lab-stop').onclick=()=>state.preview?.audio.pause();
$('lab-form').onsubmit=run(async e=>{e.preventDefault();const settings=edit();const result=await api('studio/tracks/'+encodeURIComponent(state.lab.id)+'/preparation',{revision:state.revision,preparation:{...state.prep,cue_in:settings.start,cue_out:settings.end}});state.revision=result.revision;state.prep=result.preparation||state.prep;message('Preparation saved. Export settings apply to this session.');});
$('lab-export').onclick=run(async()=>{requireServerEvents();const result=await api('studio/tracks/'+encodeURIComponent(state.lab.id)+'/export',edit());const job={id:result.id,reading:false,dirty:false};pendingExports.set(job.id,job);message('Export queued · waiting for its completion event');await checkExport(job);});
async function loadPlaylists(){const data=await api('studio/playlists');renderSavedPlaylists(data);for(const id of ['station-playlist','player-playlist']){const select=$(id),old=select.value;select.replaceChildren();for(const p of data.playlists||[]){const option=node('option',p.name+' · '+(p.tracks?.length||0)+' songs'+(p.kind==='smart'?' · Smart':''));option.value=p.id;select.append(option);}if([...select.options].some(o=>o.value===old))select.value=old;}}
$('remote-source-stop').onclick=run(async()=>{requireServerEvents();if(!remoteSourceControl||!state.signedIn)throw Error('Sign in to stop the source.');await api('stop',{});await status();message('Source playback stopped. Browser audio was kept.');});
$('player-server-stop').onclick=run(async()=>{requireServerEvents();await api('stop',{});await status();message('Server playback stopped.');});
async function playSavedPlaylist(id){if(!id)throw Error('Create or select a saved playlist first.');const requestedServer=serverOutput();if(requestedServer){await serverPlay({library_id:libraryIdentity(),playlist_id:id,shuffle:$('player-shuffle').checked,server_speakers:true});pauseOthers(null);message('Playlist started on server speakers.');await status();return;}message('Loading playlist for this device…');const data=await api('player/playlist?library_id='+encodeURIComponent(libraryIdentity())+'&playlist_id='+encodeURIComponent(id));const tracks=[...(data.tracks||[])];if(!tracks.length)throw Error('This playlist has no available songs.');if(data.selection_mode==='ordered'&&$('player-shuffle').checked){for(let i=tracks.length-1;i>0;i--){const j=Math.floor(Math.random()*(i+1));[tracks[i],tracks[j]]=[tracks[j],tracks[i]];}}state.queue=tracks.slice(1);renderQueue();await playHere(tracks[0]);message(data.selection_mode==='eligible_snapshot'?'Playing this Smart Playlist selection on this device. Continuous DJ selection is available on Server speakers.':'Playing the playlist on this device. Server playback was kept.');}
$('player-playlist-start').onclick=run(()=>playSavedPlaylist($('player-playlist').value));
$('station-start').onclick=run(async()=>{requireServerEvents();const id=$('station-playlist').value;if(!id)throw Error('Select a saved server playlist first.');const current=state.liveStatus;await serverPlay({library_id:libraryIdentity(),playlist_id:id,shuffle:false,server_speakers:serverOutput()||Boolean(current.server_output)});message('Server playlist started.');await status();});$('station-stop').onclick=run(async()=>{requireServerEvents();await api('stop',{});await status();});$('listen').onclick=run(async()=>{const a=$('station-audio');a.src='/listen.mp3';pauseOthers(a);await a.play();});$('stop-listen').onclick=()=>{$('station-audio').pause();$('station-audio').removeAttribute('src');$('station-audio').load();};
function googleCastStatus(s){
 const outputs=(s?.casting?.outputs||[]).filter(output=>output.protocol==='google_cast'||output.protocol==='dlna');
 $('google-cast-status').textContent=outputs.map(output=>[output.receiver_name,output.state==='error'?(output.message||'Could not play'):output.state].filter(Boolean).join(' · ')).join(' / ')||'No speakers are playing.';
 $('google-cast-start').disabled=!state.reportAccess||!s?.running;
 $('google-cast-stop').disabled=!state.reportAccess;
}
async function changeGoogleSpeakers(start){
 requireServerEvents();
 const speakers=[...$('google-cast-device').selectedOptions];
 if(!speakers.length)throw Error('Find and select at least one speaker.');
 const results=await Promise.allSettled(speakers.map(option=>{
  if(option.value.startsWith('dlna:')){
   return api('dlna/'+(start?'start/':'stop/')+encodeURIComponent(option.value.slice(5)),{});
  }
  return start
   ?api('google-cast/start',{device_id:option.value})
   :api('google-cast/stop/'+encodeURIComponent(option.value),{});
 }));
 const errors=results.flatMap((result,index)=>result.status==='rejected'
  ?[speakers[index].textContent+': '+(result.reason?.message||String(result.reason))]:[]);
 message(errors.length?errors.join(' / '):start?'Connecting to the selected speakers.':'Stopping the selected speakers.',errors.length>0);
}
$('google-cast-find').onclick=run(async()=>{
 const button=$('google-cast-find'), select=$('google-cast-device'), label=$('google-cast-status');
 button.disabled=true;
 label.textContent='Finding speakers…';
 const types=[];
 const capabilities=state.bootstrap?.capabilities||{};
 if(capabilities.google_cast_server_owned)types.push(['google-cast','Google']);
 if(capabilities.dlna_cast_server_owned)types.push(['dlna','DLNA']);
 try{
  const found=await Promise.allSettled(types.map(([protocol])=>api(protocol+'/discover',{})));
  const selected=new Set([...select.selectedOptions].map(option=>option.value));
  const errors=[];
  select.replaceChildren();
  for(const [index,result] of found.entries()){
   const [protocol, name]=types[index];
   if(result.status==='rejected'){
    errors.push('Could not find '+name+' speakers.');
    continue;
   }
   for(const device of result.value.devices||[]){
    const prefix=protocol==='dlna'?'dlna:':'';
    const option=node('option',(device.name||'Speaker')+' · '+name);
    option.value=prefix+device.id;
    option.selected=selected.has(option.value);
    select.append(option);
   }
  }
  const summary=select.options.length?'Choose one or more speakers.':'No speakers found on this network.';
  label.textContent=[summary,...errors].join(' ');
 }finally{
  button.disabled=false;
 }
});
$('google-cast-start').onclick=run(()=>changeGoogleSpeakers(true));
$('google-cast-stop').onclick=run(()=>changeGoogleSpeakers(false));
function renderMixReports(s){
 const report=s?.mix_report,ready=Boolean(state.reportAccess&&state.signedIn&&report?.ready&&!report.error);
 $('mix-report-status').textContent=report?.error?'Mix history: '+report.error:report?.last_id?'Last mix: '+report.outgoing+' → '+report.incoming+(report.flagged?' · Flagged':'')+' · '+report.flagged_count+' flagged':report?.ready?'No mix recorded yet.':'Mix history is unavailable or loading.';
 $('mix-report-flag').disabled=!ready||!report?.last_id;
 for(const kind of ['json','csv'])$('mix-report-'+kind).disabled=!ready||!(report?.flagged_count>0);
}
$('mix-report-flag').onclick=run(async()=>{
 requireServerEvents();const report=state.liveStatus?.mix_report;if(!report?.ready||!report.last_id||report.error)throw Error('No mix is available to flag.');
 const reason=$('mix-report-reason').value||null;await api('mix-reports/flag',{id:report.last_id,reason});message('Mix flag queued on this server.');
});
for(const kind of ['json','csv'])$('mix-report-'+kind).onclick=run(async()=>{
 requireServerEvents();const response=await fetch('/api/mix-reports/export/'+kind,{credentials:'same-origin',redirect:'error',cache:'no-store'});
 if(!response.ok){if(response.status===401)signInRequired();throw Error(await response.text()||'Mix report export failed.');}
 const blob=await response.blob(),url=URL.createObjectURL(blob),link=node('a');link.href=url;link.download='flagged-mixes.'+kind;document.body.append(link);link.click();link.remove();setTimeout(()=>URL.revokeObjectURL(url),0);message('Flagged mix report downloaded.');
});
async function status(s=state.liveStatus){if(!s)return;state.liveStatus=s;
 const memory = $('memory-use');
 if (memory) memory.textContent = s.resident_bytes ? 'Server memory · ' + Math.round(s.resident_bytes / 1048576) + ' MiB' : '';
 $('library-reload').textContent=s.catalog_state==='ready'?'Reconnect Library servers':'Reload Library';renderCastIdentity(s);renderMixReports(s);googleCastStatus(s);state.serverSpeakers=Boolean(s.server_output);$('player-issues').textContent=s.player_failures?`${s.player_failures} unavailable song occurrence(s) skipped. ${s.player_last_issue||''}`:'';state.serverQueueRunning=s.running&&s.source==='player_queue';if(serverOutput())$('player-title').textContent=s.now_playing||(s.preparing?'Preparing server playback…':s.running?'Server playback active':'Server playback stopped');$('connection').textContent=state.signedIn?(state.bootstrap?.password_required===false?'Connected · Trusted LAN':'Signed in · Server online'):'Server online · Sign in';$('station-title').textContent=s.now_playing||(s.preparing?'Preparing broadcast…':s.running?'Broadcast active':'Nothing playing on the server');$('station-detail').textContent=(s.on_air?'On air':'Off air')+' · '+s.listeners+' listeners · '+(s.station_name||'AMP Cast');$('listen').disabled=!s.running;if(s.analysis){const a=s.analysis;state.analysisEnabled=Boolean(a.enabled);$('analysis-status').textContent=(a.paused_for_radio?'Paused during broadcast':a.enabled?'Analysis enabled':'Analysis paused')+' · '+(a.completed||0)+' prepared · '+(a.reused_or_claimed||0)+' reused · '+(a.failed||0)+' failed'+(a.configured_interval_unsupported?' · Legacy refresh interval unsupported; updates follow file events':' · Updates follow file events')+(a.error?' · '+a.error:'');$('analysis-control').disabled=false;$('analysis-control').textContent=a.enabled?'Pause server analysis':'Resume server analysis';}else{$('analysis-status').textContent='Analysis controls unavailable on this server.';$('analysis-control').disabled=true;}if(s.refresh_analysis){const r=s.refresh_analysis;state.refreshPaused=Boolean(r.manually_paused);$('analysis-refresh-status').textContent=`Re-analysis: ${r.pending||0} pending · ${r.completed||0} completed · ${r.failed||0} failed`+(r.paused_for_radio?' · Waiting for broadcast to stop':'')+(r.manually_paused?' · Paused':'');$('analysis-refresh-pause').hidden=!r.pending&&!r.manually_paused;$('analysis-refresh-pause').textContent=r.manually_paused?'Resume re-analysis':'Pause re-analysis';}if(s.error)message(s.error,true);else if(s.server_output_error)message(s.server_output_error,true);}
let podcastData=null;
function podcastFeed(feed,subscribed){const section=node('section',undefined,'panel');section.append(node('h2',feed.title||feed.url),node('p',feed.description||''));section.append(action(subscribed?'Unsubscribe':'Subscribe',async()=>{if(!podcastData)podcastData=await api('studio/podcasts');const urls=(podcastData.feeds||[]).map(f=>typeof f==='string'?f:f.url);const feeds=subscribed?urls.filter(u=>u!==feed.url):[...new Set([...urls,feed.url])];await api('studio/podcasts',{revision:podcastData.revision,feeds});message(subscribed?'Subscription removed.':'Podcast subscribed.');await loadPodcasts();}));for(const episode of feed.episodes||[]){const details=node('details'),summary=node('summary',episode.title||'Untitled episode');details.append(summary,node('p',(episode.date||'')+(episode.duration?' · '+episode.duration:'')),node('p',episode.description||''));if(episode.url){const audio=document.createElement('audio');audio.controls=true;audio.preload='none';try{const url=new URL(episode.url);if(['https:','http:'].includes(url.protocol))audio.src=url.href;}catch{}details.append(audio);}section.append(details);}return section;}
async function loadPodcasts(){const host=$('podcast-content');try{podcastData=await api('studio/podcasts');$('podcast-state').textContent='RSS subscriptions · Episode audio plays directly from its publisher.';host.replaceChildren();const form=node('form'),label=node('label','RSS feed URL'),input=document.createElement('input');input.type='url';input.required=true;input.placeholder='https://publisher.example/feed.xml';label.append(input);const submit=node('button','Preview feed');submit.type='submit';form.append(label,submit);const preview=node('div');preview.className='podcast-preview';function revealPreview(feed){preview.replaceChildren(podcastFeed(feed,false));const heading=preview.querySelector?.('h2');if(heading){heading.tabIndex=-1;heading.focus({preventScroll:true});heading.scrollIntoView?.({behavior:'smooth',block:'start'});}};form.onsubmit=run(async e=>{e.preventDefault();message('Fetching podcast feed…');const feed=await api('studio/podcasts/preview',{url:input.value});revealPreview(feed);message('Feed preview ready.');});const searchForm=node('form'),searchLabel=node('label','Find podcasts'),searchInput=document.createElement('input');searchInput.type='search';searchInput.required=true;searchInput.placeholder='Title or topic';searchLabel.append(searchInput);const searchButton=node('button','Search directory');searchButton.type='submit';const results=node('div');results.className='podcast-results';searchForm.append(searchLabel,searchButton);searchForm.onsubmit=run(async e=>{e.preventDefault();message('Searching podcast directory…');const data=await api('studio/podcasts/search?q='+encodeURIComponent(searchInput.value));results.replaceChildren();for(const result of data.results||[]){const url=result.feedUrl||result.feed_url||result.url;if(!url)continue;const item=node('div',undefined,'panel');item.append(node('h2',result.collectionName||result.title||url),node('p',result.artistName||result.author||''),action('Preview episodes',async()=>{message('Fetching episodes…');const feed=await api('studio/podcasts/preview',{url});revealPreview(feed);message('Feed preview ready.');}));results.append(item);}message(results.children.length?'Select a podcast to preview its episodes.':'No podcasts found. Try another search.');});host.append(searchForm,results,form,preview);for(const feed of podcastData.feeds||[]){if(typeof feed==='string'){const item=node('div',undefined,'panel');item.append(node('p',feed),action('Open podcast',async()=>{message('Fetching episodes…');const detail=await api('studio/podcasts/preview',{url:feed});item.replaceChildren(podcastFeed(detail,true));message('Episodes loaded.');}));host.append(item);}else host.append(podcastFeed(feed,true));}if(!podcastData.feeds?.length)host.append(node('p','No subscriptions yet. Preview an RSS feed to subscribe.'));}catch(e){$('podcast-state').textContent='Podcast management is not available from this server: '+e.message;}}
$('analysis-refresh-pause').onclick=run(async()=>{requireServerEvents();await api('analysis/reanalyse/pause',{library_id:libraryIdentity(),paused:!state.refreshPaused});});
$('analysis-reanalyse').onclick=run(async()=>{requireServerEvents();await globalThis.AmpReanalysis({request:body=>api('analysis/reanalyse',body),playlists:async()=>(await api('studio/playlists')).playlists||[],library:libraryIdentity,feedback:message});});
$('analysis-control').onclick=run(async()=>{requireServerEvents();$('analysis-control').disabled=true;try{await api('analysis/'+(state.analysisEnabled?'pause':'resume'),{});await status();message(state.analysisEnabled?'Server analysis enabled.':'Server analysis paused.');}finally{$('analysis-control').disabled=false;}});window.addEventListener?.('hashchange',()=>{const id=location.hash.slice(1);if(modules.map(x=>x.toLowerCase().replace('-','')).includes(id))view(id);});
$('player-audio').onerror=()=>message('Playback unavailable. Reconnect and select the song again.',true);$('station-audio').onerror=()=>message('Broadcast audio unavailable. Check that the server is playing.',true);
function sourceDisconnected(error){renderCastIdentity(null);setServerAccess(false);updateInitialized=false;$('connection').textContent='Disconnected · live updates unavailable';$('server-update-status').textContent='Disconnected · choose Connect updates to resume.';message(error,true);}
statusStream=new AmpStatusStream({snapshot:s=>{status(s).catch(e=>message(e.message,true));if(state.reloadRequested&&s.catalog_state==='ready'){state.reloadRequested=false;run(connect)();}},ready:()=>{setServerAccess(state.signedIn);status().catch(e=>message(e.message,true));refreshTasks();readServerUpdate();},changed:changes=>{if(changes.tasks)refreshTasks();if(changes.update)readServerUpdate(true);},disconnected:sourceDisconnected});
$('live-connect').onclick=()=>statusStream.connect();
$('library-reload').onclick=run(async()=>{requireServerEvents();const current=state.liveStatus,server=current?.server_id;if(!server)throw Error('Connect to this server before reconnecting its Library.');if(current.catalog_state==='ready'){if(!current.library_id)throw Error('This Library is not ready.');await api('library/peers/reconnect',{},$('password').value||undefined,{headers:{'x-amp-server':server,'x-amp-library':current.library_id}});message('Library server discovery finished.');return;}state.reloadRequested=true;try{await api('library/reload',{},$('password').value||undefined,{headers:{'x-amp-server':server}});}catch(error){state.reloadRequested=false;throw error;}message('Library reload requested · waiting for its result.');});
window.addEventListener?.('pagehide',()=>{djRequests?.close();statusStream.close();});
view(modules.map(x=>x.toLowerCase().replace('-','')).includes(location.hash.slice(1))?location.hash.slice(1):'player');statusStream.connect();run(connect)();
// Only initial connection and actual updater mutations read private update state.
async function readServerUpdate(force=false){if(!state.signedIn||!statusStream?.active||(!force&&updateInitialized))return;if(updateReading){updateQueued|=force;return;}updateReading=true;updateInitialized=true;try{const result=await api('update');$('server-update').disabled=result.busy||!result.available;$('server-update-cancel').hidden=!result.busy;$('server-update-status').textContent=result.update?.status||('Installed '+result.version+'. Update checks the official release channel.');}catch(error){$('server-update-status').textContent='Update status unavailable: '+error.message;}finally{updateReading=false;if(updateQueued){updateQueued=false;readServerUpdate(true);}}}
$('server-update').onclick=run(async()=>{requireServerEvents();$('server-update').disabled=true;await api('update/install',{});message('Update requested · waiting for server events.');});
$('server-update-cancel').onclick=run(async()=>{requireServerEvents();await api('update/cancel',{});message('Update cancellation requested · waiting for server events.');});
// Devices: pairing is automatic; every change here needs the server password (Sign in).
let deviceTab='paired',deviceRows=[];
const deviceActions={pending:[['approve','Approve'],['block','Block']],paired:[['ban','Ban'],['block','Block'],['unpair','Unpair']],banned:[['unban','Unban'],['block','Block']],blocked:[['unblock','Unblock']]};
const deviceConfirm={ban:'Ban this device? Its playlists disappear for everyone else until you unban it. It can still back up its own playlists.',block:'Block this device? It stops working with this server at once and can’t pair again until you unblock it.',unpair:'Unpair this device? It’s removed from this server. With automatic pairing on, it pairs again next time it connects.'};
function lastSeen(at){if(!at)return 'never';const minutes=Math.round((Date.now()/1000-at)/60);return minutes<1?'just now':minutes<60?minutes+' min ago':minutes<1440?Math.round(minutes/60)+' h ago':new Date(at*1000).toLocaleDateString();}
function drawDevices(){
 async function loadServerPairing(){
 const details=await api('devices/pairing-link');
 const {server_id,library_id,public_key,authority}=details;
 $('own-server-pairing').value=JSON.stringify({base:location.origin,server_id,library_id,public_key});
 $('server-pairing-note').textContent=authority?'Linked to '+authority.base:'This server is not linked.';
}
$('load-server-pairing').onclick=run(loadServerPairing);
$('server-pairing-form').onsubmit=run(async e=>{
 e.preventDefault();
 let authority;
 try{authority=JSON.parse($('main-server-pairing').value);}catch{throw Error('Paste the pairing details shown on the main server.');}
 if(!authority||typeof authority!=='object'||Array.isArray(authority))throw Error('Paste the pairing details shown on the main server.');
 await api('devices/pairing-link',{authority});
 $('main-server-pairing').value='';
 await loadServerPairing();
});
$('remove-server-pairing').onclick=run(async()=>{
 await api('devices/pairing-link',{authority:null});
 await loadServerPairing();
});
for(const b of document.querySelectorAll('[data-devices]')){const tab=b.dataset.devices,count=deviceRows.filter(d=>d.status===tab).length;b.textContent=tab[0].toUpperCase()+tab.slice(1)+' ('+count+')';b.setAttribute('aria-selected',String(tab===deviceTab));}
 const shown=deviceRows.filter(d=>d.status===deviceTab);
 $('device-list').replaceChildren(...shown.map(d=>{const li=node('li');li.append(node('strong',d.name),node('span',' · '+(d.platform==='android'?'phone':d.platform==='desktop'?'computer':d.platform||'device')+' · last seen '+lastSeen(d.last_seen)+' '));for(const [act,label] of deviceActions[deviceTab])li.append(action(label,()=>manageDevice(d,act)),' ');return li;}));
 $('devices-note').textContent=shown.length?'':'No '+deviceTab+' devices.';
}
async function loadDevices(){
 $('devices-open-note').hidden=!!state.liveStatus?.password_required;
 try{const data=await api('devices');deviceRows=data.devices;$('auto-pairing').checked=data.auto_pairing;}
 catch(error){deviceRows=[];drawDevices();$('devices-note').textContent=error.message;return;}
 drawDevices();
}
async function manageDevice(device,act){if(deviceConfirm[act]&&!confirm(deviceConfirm[act]))return;await api('devices/'+encodeURIComponent(device.device_id)+'/'+act,{});await loadDevices();}
$('auto-pairing').onchange=run(async()=>{try{await api('devices/settings',{auto_pairing:$('auto-pairing').checked});}finally{await loadDevices();}});
async function loadServerPairing(){
 const details=await api('devices/pairing-link');
 const {server_id,library_id,public_key,authority}=details;
 $('own-server-pairing').value=JSON.stringify({base:location.origin,server_id,library_id,public_key});
 $('server-pairing-note').textContent=authority?'Linked to '+authority.base:'This server is not linked.';
}
$('load-server-pairing').onclick=run(loadServerPairing);
$('server-pairing-form').onsubmit=run(async e=>{
 e.preventDefault();
 let authority;
 try{authority=JSON.parse($('main-server-pairing').value);}catch{throw Error('Paste the pairing details shown on the main server.');}
 if(!authority||typeof authority!=='object'||Array.isArray(authority))throw Error('Paste the pairing details shown on the main server.');
 await api('devices/pairing-link',{authority});
 $('main-server-pairing').value='';
 await loadServerPairing();
});
$('remove-server-pairing').onclick=run(async()=>{
 await api('devices/pairing-link',{authority:null});
 await loadServerPairing();
});
for(const b of document.querySelectorAll('[data-devices]'))b.onclick=()=>{deviceTab=b.dataset.devices;drawDevices();};
$('find-pages').onclick = async () => {
 const button = $('find-pages');
 const list = document.getElementById('network-pages');
 button.disabled = true;
 list.textContent = 'Looking for web pages…';
 try {
  const pages = await api('web-pages');
  list.replaceChildren();
  if (!pages.length) list.textContent = 'No pages found yet. Try again in a moment.';
  for (const page of pages) {
   const link = document.createElement('a');
   link.href = page.url;
   link.target = '_blank';
   link.rel = 'noopener noreferrer';
   link.textContent = page.name + ' · ' + page.role + ' · ' + page.url;
   const row = document.createElement('p');
   row.append(link);
   list.append(row);
  }
 } catch (error) {
  list.textContent = error.message;
 } finally {
  button.disabled = false;
  button.textContent = 'Refresh web pages';
 }
};
})();
