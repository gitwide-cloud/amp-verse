const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function studio() {
  const source = fs.readFileSync(__dirname + '/studio.js', 'utf8');
  const start = source.indexOf('const CAST_IDENTITY_PANELS');
  const end = source.indexOf('const modules=', start);
  assert(start >= 0 && end > start);
  const elements = new Map();
  function get(id) {
    if (!elements.has(id)) {
      elements.set(id, {
        hidden: false,
        children: [],
        replaceChildren(...children) { this.children = children; },
        removeAttribute(name) { delete this[name]; },
      });
    }
    return elements.get(id);
  }
  const context = vm.createContext({document: {createElement: () => ({})}, $: get});
  vm.runInContext(source.slice(start, end), context);
  return {get, render: context.renderCastIdentity};
}

function status() {
  return {
    running: true,
    server_id: 'server-a',
    station_id: 'station-a',
    casting: {
      version: 1,
      owner_server_id: 'server-a',
      owner_station_id: 'station-a',
      host_label: 'Laptop A',
      source_label: 'Player',
      control_target: 'player',
      control_url: 'https://example.invalid/',
      outputs: [{
        protocol: 'google_cast',
        receiver_name: 'Kitchen',
        state: 'playing',
        confirmed_active: true,
        controller_active: true,
      }],
    },
  };
}

test('Studio shows one source and speaker on both Cast displays', () => {
  const page = studio();
  const source = status();
  page.render(source);
  for (const panel of ['player', 'station']) {
    assert.equal(page.get(panel + '-cast-route').textContent, 'Laptop A · Player → Kitchen');
    assert.equal(page.get(panel + '-cast-badge').hidden, false);
    assert.equal(page.get(panel + '-cast-control').href, '/?control=source#player');
    assert.equal(page.get(panel + '-cast-control').hidden, false);
  }
  source.casting.control_target = 'station';
  page.render(source);
  assert.equal(page.get('station-cast-control').href, '/#cast');
  assert.equal(page.get('station-cast-control').textContent, 'Control source · Server ↗');
});

test('Studio keeps the Google speaker visible when the DLNA speaker pauses', () => {
  const page = studio();
  const source = status();
  source.casting.outputs.push({
    protocol: 'dlna', receiver_name: 'Office', state: 'playing',
    confirmed_active: true, controller_active: true,
  });
  page.render(source);
  const badge = page.get('station-cast-badge');
  assert.deepEqual(Array.from(badge.children, item => item.textContent), [
    '● Google · Kitchen · Playing', '● DLNA · Office · Playing',
  ]);
  source.casting.outputs[1].state = 'paused';
  page.render(source);
  assert.equal(badge.children.length, 1);
  assert.equal(badge.children[0].textContent, '● Google · Kitchen · Playing');
});

test('Studio clears the playing badge when the connection or playback ends', () => {
  const page = studio();
  const changes = [
    source => { source.casting.outputs[0].state = 'connecting'; },
    source => { source.casting.outputs[0].state = 'paused'; },
    source => { source.casting.outputs[0].confirmed_active = false; },
    source => { source.casting.outputs[0].controller_active = false; },
    source => { source.running = false; },
  ];
  for (const protocol of ['google_cast', 'dlna']) {
    for (const change of changes) {
      const source = status();
      source.casting.outputs[0].protocol = protocol;
      change(source);
      page.render(source);
      assert.equal(page.get('station-cast-badge').hidden, true);
    }
  }
  page.render(null);
  const control = page.get('station-cast-control');
  assert.equal(control.hidden, true);
  assert.equal(control.href, undefined);
});

test('Studio ignores playback from the wrong host and unrecognized speaker types', () => {
  const page = studio();
  const source = status();
  source.casting.owner_server_id = 'different-server';
  page.render(source);
  const control = page.get('station-cast-control');
  const badge = page.get('station-cast-badge');
  assert.equal(control.hidden, true);
  assert.equal(badge.hidden, true);
  source.casting.owner_server_id = source.server_id;
  source.casting.outputs[0].protocol = 'unknown';
  source.casting.control_target = 'https://example.invalid/';
  page.render(source);
  assert.equal(badge.hidden, true);
  assert.equal(control.hidden, true);
  assert.equal(control.href, undefined);
});
