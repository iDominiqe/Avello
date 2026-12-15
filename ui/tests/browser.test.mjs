import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Script } from 'node:vm';
import { buildSession } from '../build/test/utils/session.js';
import { recordVisit, sleepCandidates, sleepLimits } from '../build/test/utils/tabPolicy.js';

function tab(id, attrs = {}) {
  return { id, title: id, url: 'https://' + id + '.test', windowId: 'main',
    loading: false, muted: false, pinned: false, incognito: false,
    lastAccessedAt: 1, workspaceId: 'work', favicon: 'data:image/png;base64,ABC', ...attrs };
}
const split = { enabled: true, orientation: 'vertical', paneIds: ['a','b'], ratio: 0.6 };

test('split session uses the same keys as Rust and excludes icon payloads', () => {
  const session = buildSession([tab('a'), tab('b')], 'b', [], 'work', split);
  assert.deepEqual(session.split.pane_ids, ['a','b']);
  assert.equal(session.active_tab_id, 'b');
  assert.ok(!JSON.stringify(session).includes('data:image'));
});

test('private page, active selection and split references stay out of session', () => {
  const session = buildSession([tab('a'), tab('b',{incognito:true})], 'b', [], 'work', split);
  assert.equal(session.split,null);
  assert.equal(session.active_tab_id,'a');
  assert.ok(!JSON.stringify(session).includes('b.test'));
  assert.equal(buildSession([tab('x',{incognito:true})],'x',[],'work',null).active_tab_id,null);
});

test('next navigation preserves all 2500 imported entries and merges a reload', () => {
  const history = Array.from({length:2500}, (_,id) => tab(String(id)));
  const next = recordVisit(history,tab('new'));
  assert.equal(next.length,2501);
  assert.equal(recordVisit(next,tab('new')).length,2501);
  assert.equal(next.at(-1).id,'2499');
});

test('memory pressure protects pinned, visible, loading, sleeping and private tabs', () => {
  const tabs = [tab('a'),tab('b'),tab('video',{pinned:true}),tab('private',{incognito:true}),
    tab('old'),tab('loading',{loading:true}),tab('asleep',{sleeping:true}),tab('home',{url:'about:newtab'})];
  assert.deepEqual(sleepCandidates(tabs, new Set(['a','b']),{},true,120000).map(t => t.id),['old']);
  assert.deepEqual(sleepCandidates(tabs, new Set(),{tab_sleeping_enabled:false},true,120000),[]);
});

test('low memory can tighten the budget without overriding smaller custom limits', () => {
  assert.deepEqual(sleepLimits({performance_mode:'eco'},false),{minutes:3,max:4});
  assert.deepEqual(sleepLimits({max_active_webviews:2},true),{minutes:1,max:2});
  assert.deepEqual(sleepLimits({max_active_webviews:16,tab_sleep_timeout_mins:30},false),{minutes:30,max:16});
});

// Exercise the same initialization script that Rust sends to each document.
function simulatePage() {
  const source = readFileSync(new URL('../../core/src/adblock.rs', import.meta.url), 'utf8');
  const template = source.match(/r#"(\(\(\) => \{\{[\s\S]*?__BROWSER_CORE_INIT__[\s\S]*?\}\}\)\(\);)"#/);
  assert.ok(template, 'Missing page initialization script');
  const script = new Script(template[1]
    .replace(/\{(?:initially_muted|adblock_enabled|page_zoom_enabled|block_fingerprinting)\}/g, 'false')
    .replace(/\{(?:whitelist_json|hosts_json)\}/g, '[]')
    .replaceAll('{{', '{').replaceAll('}}', '}'));
  const events = new Map();
  const document = {
    readyState: 'complete',
    addEventListener(name, callback) { events.set(name, callback); },
    querySelector() { return null; },
    querySelectorAll() { return []; },
  };
  const window = {
    scrollX: 9, scrollY: 200, addEventListener() {},
    RTCPeerConnection: class {
      addEventListener(name, callback) { this[name] = callback; }
    },
    AudioContext: class { state = 'running'; },
  };
  script.runInNewContext({
    window, document, location: { hostname: 'example.test' },
    MutationObserver: class { disconnect() {} observe() {} },
  }, { timeout: 2000 });
  return { document, window, events, probe: window.__avelloSleepPoint };
}

test('sleep probe remembers scroll and refuses pages with form changes or embedded frames', () => {
  const { document, events, probe } = simulatePage();
  assert.deepEqual([...probe()], [9, 200]);
  document.querySelector = () => ({});
  assert.equal(probe(), null);
  document.querySelector = () => null;
  events.get('input')();
  assert.equal(probe(), null);
});

test('sleep probe protects active media, Web Audio and WebRTC calls', () => {
  const { document, window, probe } = simulatePage();
  const media = { paused: false, ended: false };
  document.querySelectorAll = () => [media];
  assert.equal(probe(), null);
  media.paused = true;
  const audio = new window.AudioContext();
  assert.equal(probe(), null);
  audio.state = 'suspended';
  assert.ok(probe());
  const call = new window.RTCPeerConnection();
  assert.equal(probe(), null);
  call.connectionState = 'closed';
  call.connectionstatechange();
  assert.ok(probe());
});
