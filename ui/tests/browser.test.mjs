import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Script } from 'node:vm';
import { buildSession } from '../build/test/utils/session.js';
import { previewSite, previewPosition, ThumbnailCache } from '../build/test/utils/tabPreview.js';
import { recordVisit, sleepCandidates, sleepLimits } from '../build/test/utils/tabPolicy.js';
import {
  assignTabGroup,
  buildTabStripEntries,
  createGroupRecord,
  pruneEmptyGroups,
  toggleGroupCollapsed,
} from '../build/test/utils/tabGroups.js';
import { defaultSpacePrefs, reorderWidgets } from '../build/test/utils/spacePrefs.js';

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


import { defaultDock, visibleDock, moveDock } from '../build/test/utils/dock.js';

test('dock preserves intentional empty lists and ignores duplicate or unknown actions', () => {
  assert.deepEqual(visibleDock(), defaultDock);
  assert.deepEqual(visibleDock([]), []);
  assert.deepEqual(visibleDock(['tabs','x','home','tabs']), ['tabs','home']);
});

test('dock reorders in both directions without mutating saved settings', () => {
  const items = ['home','tabs','style'];
  const next = moveDock(items, 'home', 'style');
  assert.deepEqual(next, ['tabs','style','home']);
  assert.deepEqual(moveDock(next, 'home', 'tabs'), items);
  assert.deepEqual(moveDock(items, 'search', 'home'), items);
  assert.deepEqual(items, ['home','tabs','style']);
});


import { reorderTabs } from '../build/test/utils/tabOrder.js';

test('moving tabs preserves other workspace slots and indexes', () => {
  const tabs = ['a', 'outside', 'b', 'c'].map((id, index) => ({ id, index }));
  const next = reorderTabs(tabs, ['a', 'b', 'c'], 2, 0);
  assert.deepEqual(next.map(t => t.id), ['c', 'outside', 'a', 'b']);
  assert.equal(next[1], tabs[1]);
  assert.deepEqual(next.map(t => t.index), [0, 1, 2, 3]);
  assert.deepEqual(reorderTabs(next, ['c', 'a', 'b'], 0, 2), tabs);
});

test('reject stale or invalid tab drops', () => {
  const tabs = [{ id: 'a', index: 0 }, { id: 'b', index: 1 }];
  assert.equal(reorderTabs(tabs, ['b','a'], 0, 1), tabs);
  assert.equal(reorderTabs(tabs, ['a','b'], 0, 2), tabs);
});

test('previews never expose credentials, private tabs, or internal pages', () => {
  const cache = new ThumbnailCache();
  assert.equal(previewSite(tab('a', {url:'https://name:secret@example.org/p?q=1'})), 'example.org');
  for (const attrs of [{incognito:true}, {url:'about:blank'}, {url:'file:///C:/local'}, {loading:true}, {sleeping:true}]) {
    cache.put(tab('a', attrs), 'secret');
    assert.equal(cache.get(tab('a')), undefined);
  }
});

test('previews are bounded and dropped on navigation, reload and close', () => {
  const cache = new ThumbnailCache();
  for (let i = 0; i < 25; i++) cache.put(tab(String(i)), 'jpeg');
  assert.equal(cache.get(tab('0')), undefined);
  assert.equal(cache.get(tab('1', {sleeping:true})), 'jpeg');
  assert.equal(cache.get(tab('1', {incognito:true})), undefined);
  cache.prune([tab('1', {url:'https://changed.org'}), tab('2', {loading:true}), tab('3')]);
  for (const id of ['1','2','4']) assert.equal(cache.get(tab(id)), undefined);
  assert.equal(cache.get(tab('3')), 'jpeg');
});

test('preview stays inside narrow windows and opens beside vertical tabs', () => {
  const right = {left:610, right:790, top:600, bottom:640};
  assert.deepEqual(previewPosition(right, true, 800, 706), {x:314,y:484});
  assert.deepEqual(previewPosition({...right, bottom:30}, false, 800, 706), {x:506,y:38});
  assert.deepEqual(previewPosition({left:8,right:210,top:50,bottom:90}, true, 800, 706), {x:218,y:50});
});

test('tab groups group tabs, collapse inactive ones, keep active tab, and persist in session', () => {
  const grp = createGroupRecord('Работа', '#06b6d4', 'work');
  let list = [tab('a'), tab('b'), tab('c')];
  list = assignTabGroup(list, 'a', grp.id);
  list = assignTabGroup(list, 'b', grp.id);
  const openEntries = buildTabStripEntries(list, [grp], 'c');
  assert.equal(openEntries.filter(e => e.kind === 'group-header').length, 1);
  assert.equal(openEntries.filter(e => e.kind === 'tab').length, 3);

  const collapsed = toggleGroupCollapsed([grp], grp.id);
  const collapsedEntries = buildTabStripEntries(list, collapsed, 'a');
  // Active tab 'a' inside collapsed group stays visible while inactive 'b' hides
  assert.deepEqual(
    collapsedEntries.filter(e => e.kind === 'tab').map(e => e.tab.id),
    ['a', 'c']
  );

  const session = buildSession(list, 'a', [], 'work', null, collapsed);
  assert.equal(session.groups.length, 1);
  assert.equal(session.tabs[0].group_id, grp.id);
  assert.equal(pruneEmptyGroups([grp], [tab('c')]).length, 0);
});

test('space preferences isolate workspace presets and reorder widgets cleanly', () => {
  const work = defaultSpacePrefs('work');
  const gaming = defaultSpacePrefs('gaming');
  assert.notEqual(work.speedDial[0].url, gaming.speedDial[0].url);
  assert.equal(work.wallpaperMode, 'live-grid');
  assert.equal(gaming.wallpaperMode, 'live-cosmos');
  const reordered = reorderWidgets(work.widgetOrder, 'notes', 'clock');
  assert.equal(reordered[0], 'notes');
});
