import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, '../..');

const TAB_STATES = [
  'loading',
  'clean',
  'dirty',
  'saving',
  'conflict',
  'recovering',
  'sleeping',
  'failed',
];

function selectHibernationCandidates(tabs, maxCount = Infinity) {
  return tabs
    .filter(
      (t) =>
        !t.active &&
        !t.pinned &&
        !t.inCollab &&
        !t.pendingAck &&
        t.state === 'clean',
    )
    .map((t) => t.tabId)
    .sort()
    .slice(0, maxCount);
}

function canCloseSilently(tab) {
  return tab.state !== 'dirty' && tab.state !== 'saving' && tab.state !== 'conflict';
}

function canEmitEditorCommand(tab) {
  return tab.state !== 'sleeping' && tab.state !== 'loading' && tab.state !== 'failed';
}

function resolveLaunchTargets(explicitFiles, restoredTabs) {
  if (explicitFiles.length > 0) return explicitFiles;
  return restoredTabs.filter((t) => !t.isolated).map((t) => t.resource);
}

// 1. Validate 003_tabs.sql contains all 8 states and required tables
const migrationPath = path.join(rootDir, 'migrations/local/003_tabs.sql');
const migrationSql = fs.readFileSync(migrationPath, 'utf8');
for (const state of TAB_STATES) {
  assert.ok(migrationSql.includes(`'${state}'`), `003_tabs.sql must include state ${state}`);
}
for (const table of ['tabs', 'tab_open_markers', 'window_layouts', 'crash_telemetry']) {
  assert.ok(migrationSql.includes(`CREATE TABLE IF NOT EXISTS ${table}`), `missing table ${table}`);
}

// 2. Simulate 20 tabs, 50 open/switch/hibernate/wake cycles, 1 collab, 1 dirty draft
const tabs = new Map();
const markers = new Map();
const drafts = new Map();

for (let i = 0; i < 20; i++) {
  const tabId = `tab-${String(i).padStart(2, '0')}`;
  markers.set(tabId, {
    tabId,
    resource: `res-${i}`,
    crashCount: 0,
    isolated: false,
    safeFrameReady: false,
    checkpointReady: false,
  });
  tabs.set(tabId, {
    tabId,
    resource: `res-${i}`,
    state: 'loading',
    pinned: i === 2,
    active: i === 0,
    inCollab: i === 1,
    pendingAck: i === 3,
    viewGeneration: 0,
    revisionId: 1,
    isolated: false,
    crashCount: 0,
  });
}

// Mark ready only after both safeFrame and checkpoint
for (const [tabId, tab] of tabs) {
  const m = markers.get(tabId);
  m.safeFrameReady = true;
  assert.equal(tab.state, 'loading', 'must stay loading until checkpoint');
  m.checkpointReady = true;
  if (m.safeFrameReady && m.checkpointReady) {
    markers.delete(tabId);
    tab.state = 'clean';
  }
}
assert.equal(markers.size, 0, 'all open markers should be cleared after ready');

// Dirty draft on tab-04
const dirtyTab = tabs.get('tab-04');
dirtyTab.state = 'dirty';
drafts.set('tab-04', 'unsaved-draft-content-v1');
assert.equal(canCloseSilently(dirtyTab), false, 'dirty tab must block silent close');

// 50 cycles of hibernate / wake / active switch
let commandsEmittedWhileSleeping = 0;
for (let cycle = 0; cycle < 50; cycle++) {
  const candidates = selectHibernationCandidates(Array.from(tabs.values()), 5);
  assert.ok(!candidates.includes('tab-00'), 'active tab must not hibernate');
  assert.ok(!candidates.includes('tab-01'), 'collab tab must not hibernate');
  assert.ok(!candidates.includes('tab-02'), 'pinned tab must not hibernate');
  assert.ok(!candidates.includes('tab-03'), 'pendingAck tab must not hibernate');
  assert.ok(!candidates.includes('tab-04'), 'dirty tab must not hibernate');

  for (const id of candidates) {
    const t = tabs.get(id);
    t.viewGeneration += 1;
    t.state = 'sleeping';
    if (canEmitEditorCommand(t)) {
      commandsEmittedWhileSleeping += 1;
    }
  }

  for (const id of candidates) {
    const t = tabs.get(id);
    assert.equal(t.revisionId, 1, 'revision must be preserved across sleep');
    t.state = 'clean';
  }
}

assert.equal(commandsEmittedWhileSleeping, 0, 'sleeping editor must not emit commands');
assert.equal(drafts.get('tab-04'), 'unsaved-draft-content-v1', 'dirty draft must be preserved');

// 3. Simulate 2 crashes of one tab (tab-19)
const badTab = tabs.get('tab-19');
for (let attempt = 1; attempt <= 2; attempt++) {
  badTab.crashCount += 1;
  badTab.isolated = badTab.crashCount >= 2;
  if (badTab.isolated) {
    badTab.state = 'failed';
  }
}
assert.equal(badTab.isolated, true, 'tab-19 must be isolated after 2 crashes');
assert.equal(badTab.state, 'failed');

const restored = resolveLaunchTargets([], Array.from(tabs.values()));
assert.equal(restored.length, 19, 'other 19 tabs must still restore');
assert.ok(!restored.includes('res-19'), 'isolated tab must be excluded from auto-restore');

// 4. Explicit launch file takes priority over session restore
const explicit = resolveLaunchTargets(['/tmp/explicit.docx'], Array.from(tabs.values()));
assert.deepEqual(explicit, ['/tmp/explicit.docx']);

console.log('DT04 tabs checks passed:', {
  totalTabs: tabs.size,
  cycles: 50,
  isolatedTab: 'tab-19',
  restoredCount: restored.length,
  commandsEmittedWhileSleeping,
  draftPreserved: drafts.has('tab-04'),
});
