// Exercise the shipped preview/confirm/cancel controller without network or audio.
const assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
class Element {
 constructor(tag){this.tagName=tag;this.children=[];this.style={};this.listeners={};this.value='';this.disabled=false;}
 append(...nodes){this.children.push(...nodes);if(this.tagName==='select'&&!this.value&&nodes[0])this.value=nodes[0].value;}
 setAttribute(name,value){this[name]=value;}
 addEventListener(name,fn){this.listeners[name]=fn;}
 replaceChildren(...nodes){this.children=[...nodes];this.value=nodes[0]?.value||'';}
 showModal(){this.open=true;}
 close(){this.open=false;this.listeners.close?.();}
 remove(){this.removed=true;}
}
const body=new Element('body'),document={body,createElement:tag=>new Element(tag)};
const context={document};vm.createContext(context);vm.runInContext(fs.readFileSync(require('node:path').join(__dirname,'../apps/amp-cast/web/reanalysis.js'),'utf8'),context);
const button=(dialog,text)=>dialog.children.find(node=>node.tagName==='button'&&node.textContent===text);
(async()=>{
 const calls=[],messages=[];const options={library:()=> 'fixture-library',playlists:async()=>[],feedback:message=>messages.push(message),request:async body=>{calls.push(body);return body.token?{queued:2}:{count:2,token:'fixture-token',estimate_note:'Not measured'};}};
 await context.AmpReanalysis(options);let dialog=body.children.at(-1);assert.equal(calls.length,0,'Opening never queues analysis');
 await button(dialog,'Preview count').onclick();assert.equal(calls.length,1);assert.equal(calls[0].token,undefined);assert.equal(button(dialog,'Re-analyse these songs').disabled,false);
 button(dialog,'Cancel').onclick();assert(dialog.removed);assert.equal(calls.length,1,'Cancel never confirms the preview');
 await context.AmpReanalysis(options);dialog=body.children.at(-1);await button(dialog,'Preview count').onclick();await button(dialog,'Re-analyse these songs').onclick();assert.equal(calls.at(-1).token,'fixture-token');assert(dialog.removed);assert.equal(messages.length,1);
 let complete;await context.AmpReanalysis({...options,request:()=>new Promise(resolve=>{complete=resolve;})});dialog=body.children.at(-1);const pending=button(dialog,'Preview count').onclick();const scope=dialog.children.find(node=>node.tagName==='select');scope.value='folder';await scope.onchange();complete({count:200,token:'stale',estimate_note:'Not measured'});await pending;assert.equal(button(dialog,'Re-analyse these songs').disabled,true,'An old preview cannot authorize the new scope');button(dialog,'Cancel').onclick();
 console.log('PASS: silent open, preview, cancellation, explicit confirmation and stale-scope rejection');
})().catch(error=>{console.error(error);process.exitCode=1;});
