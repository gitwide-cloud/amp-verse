'use strict';
// Exercise the shipped Remote script through source events and its actual button.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');
test('Remote flags the heard mix using the existing authenticated command path', async () => {
  const elements = new Map();
  const element = id => {
    if (!elements.has(id)) elements.set(id, {value:'',disabled:false,setAttribute(){},close(){}});
    return elements.get(id);
  };
  const commands = [];
  let socket;
  const context = vm.createContext({
    document:{getElementById:element,activeElement:null},
    location:{protocol:'http:',host:'source.test'}, TextEncoder, AbortSignal,
    crypto:require('node:crypto').webcrypto,
    WebSocket:class {
      constructor(){socket=this;}
      close(){}
    },
    fetch:async (url, options) => {
      if (url === '/api/v1/info') return {ok:true,json:async()=>({protocol:1,service:'amp-control',session:'source-session',capabilities:['websocket','state_events_v1']})};
      assert.equal(url,'/api/v1/command');
      assert.equal(options.headers['x-amp-session'],'source-session');
      const command=JSON.parse(options.body);
      commands.push(command);
      return {ok:true,json:async()=>({id:command.id,ok:true})};
    },
    setInterval:()=>{throw Error('Remote must use push events');},
  });
  vm.runInContext(fs.readFileSync(path.join(__dirname,'../apps/amp-player/web/remote.js'),'utf8'),context);
  await new Promise(setImmediate);
  const event = report => socket.onmessage({data:JSON.stringify({control:{session:'source-session'},amp:{playback_owner:'dj',mix_report:report}})});
  event({ready:true,count:0});
  assert.equal(element('flag-mix').disabled,true);
  event({ready:true,last_id:'mix-one',outgoing:'First',incoming:'Second',flagged:false});
  assert.equal(element('last-mix').textContent,'First → Second');
  assert.equal(element('flag-mix').disabled,false);
  element('flag-reason').value='beats_off';
  await element('flag-mix').onclick();
  assert.equal(commands.length,1);
  assert.equal(commands[0].action,'flag_last_transition');
  assert.equal(commands[0].reason,'beats_off');
  event({ready:true,last_id:'mix-one',outgoing:'First',incoming:'Second',flagged:true});
  assert.equal(element('flag-mix').textContent,'Flagged');
  socket.onclose();
  assert.equal(element('flag-mix').disabled,true);
});
