import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const root = process.cwd();

const platforms = JSON.parse(fs.readFileSync(path.join(root, 'release/platforms.json'), 'utf8'));
assert.ok(Array.isArray(platforms.platforms) && platforms.platforms.length >= 3, 'platforms.json must list 3 targets');
for (const p of platforms.platforms) {
  assert.ok(p.installer, `platform ${p.id} must declare installer`);
  assert.ok(Array.isArray(p.postgresBinaries) && p.postgresBinaries.some((b) => b === 'pg_dump' || b === 'pg_dump.exe'), `platform ${p.id} must list postgresBinaries`);
  assert.ok(p.updaterOwner, `platform ${p.id} must declare updaterOwner`);
}

const tauriConf = JSON.parse(fs.readFileSync(path.join(root, 'apps/desktop/src-tauri/tauri.conf.json'), 'utf8'));
assert.equal(tauriConf.bundle?.active, true, 'tauri bundle must be active');
assert.ok(Array.isArray(tauriConf.bundle?.resources), 'tauri bundle resources must include postgres payload');

const workflow = fs.readFileSync(path.join(root, '.github/workflows/desktop.yml'), 'utf8');
for (const target of ['x86_64-unknown-linux-gnu', 'x86_64-pc-windows-msvc', 'aarch64-apple-darwin']) {
  assert.ok(workflow.includes(target), `desktop.yml must include ${target}`);
}

const bundleRaw = execFileSync(
  '/usr/bin/python3',
  ['release/bundle-postgres.py', '--target', 'x86_64-unknown-linux-gnu', '--dry-run'],
  { cwd: root, env: { PATH: '' }, encoding: 'utf8' }
).toString();
const bundle = JSON.parse(bundleRaw);
for (const bin of ['postgres', 'initdb', 'pg_ctl', 'pg_dump', 'pg_restore']) {
  assert.ok(bundle.binaries.some((b) => b.endsWith(`/${bin}`)), `missing bundled binary ${bin}`);
}
assert.equal(bundle.envPath, '', 'bundle-postgres.py should run cleanly with empty PATH');

console.log('DT06 installed upgrade contract checks passed');
