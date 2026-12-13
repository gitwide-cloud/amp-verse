/* Explicit, preview-first analysis refresh. No playback actions. */
'use strict';
globalThis.AmpReanalysis = async function({request,playlists,library,feedback}) {
 try{library();}catch(error){feedback(error.message);return;}
 const dialog=document.createElement('dialog');dialog.style.width='90vw';dialog.style.maxHeight='85vh';dialog.style.overflow='auto';
 const add=(tag,text)=>{const node=document.createElement(tag);if(text)node.textContent=text;dialog.append(node);return node;};
 add('h2','Re-analyse library');add('p','Refresh generated analysis. Manual cues, reviewed beat grids, tags, playlists and dislikes stay protected.');
 const scope=add('select');scope.setAttribute('aria-label','Songs to re-analyse');for(const [value,label] of [['all','All music'],['folder','Folder'],['playlist','Playlist']]){const option=document.createElement('option');option.value=value;option.textContent=label;scope.append(option);}
 const folder=add('input');folder.placeholder='Folder relative to the music library';folder.setAttribute('aria-label','Folder relative to the music library');folder.hidden=true;
 const playlist=add('select');playlist.setAttribute('aria-label','Playlist to re-analyse');playlist.hidden=true;
 const note=add('p','Preview the selection before starting.');note.setAttribute('role','status');
 const preview=add('button','Preview count'),start=add('button','Re-analyse these songs'),cancel=add('button','Cancel');start.disabled=true;
 let closed=false,generation=0,plan=null,loaded=false;
 const selection=()=>({library_id:library(),scope:scope.value,folder:scope.value==='folder'?folder.value.trim():'',playlist_id:scope.value==='playlist'?playlist.value:''});
 const invalidate=()=>{generation++;plan=null;start.disabled=true;note.textContent='Preview the selection before starting.';};
 dialog.addEventListener('close',()=>{closed=true;generation++;dialog.remove();});cancel.onclick=()=>dialog.close();
 scope.onchange=async()=>{invalidate();folder.hidden=scope.value!=='folder';playlist.hidden=scope.value!=='playlist';if(scope.value==='playlist'&&!loaded){try{const rows=await playlists();if(closed)return;playlist.replaceChildren();for(const row of rows){const option=document.createElement('option');option.value=row.id;option.textContent=row.name;playlist.append(option);}loaded=true;if(!rows.length)note.textContent='No saved playlists are available.';}catch(error){if(!closed)note.textContent=error.message;}}};folder.oninput=invalidate;playlist.onchange=invalidate;
 preview.onclick=async()=>{invalidate();const turn=generation,body=selection();preview.disabled=true;try{const result=await request(body);if(closed||turn!==generation)return;plan={body,result};note.textContent=`${result.count} songs. Time estimate: ${result.estimate_note}`;start.disabled=!result.count;}catch(error){if(!closed&&turn===generation)note.textContent=error.message;}finally{if(!closed)preview.disabled=false;}};
 start.onclick=async()=>{if(!plan||JSON.stringify(selection())!==JSON.stringify(plan.body)){invalidate();return;}start.disabled=true;preview.disabled=true;cancel.disabled=true;try{const result=await request({...plan.body,token:plan.result.token});feedback(`${result.queued} songs queued for protected re-analysis.`);dialog.close();}catch(error){if(!closed){note.textContent=error.message;plan=null;}}finally{if(!closed){preview.disabled=false;cancel.disabled=false;}}};
 document.body.append(dialog);dialog.showModal();
};
