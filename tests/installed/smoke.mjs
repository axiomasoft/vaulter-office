import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, '../..');

const REMOTE_SCHEMES = new Set(['http:', 'https:', 'ftp:', 'ws:', 'wss:', 'javascript:', 'data:']);

/**
 * Разбирает аргументы запуска, отделяя флаги и отклоняя удалённые URL.
 * Дедуплицирует `file://` URI и локальные пути по каноническому пути.
 */
function parseLaunchTargets(args) {
  const seen = new Set();
  const accepted = [];
  const rejected = [];

  for (const raw of args) {
    if (raw.startsWith('-')) {
      continue;
    }

    if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw) && !/^[a-zA-Z]:\\/.test(raw)) {
      const url = new URL(raw);
      if (REMOTE_SCHEMES.has(url.protocol.toLowerCase())) {
        rejected.push(raw);
        continue;
      }
      if (url.protocol.toLowerCase() === 'file:') {
        const localPath = decodeURIComponent(url.pathname).normalize('NFC');
        if (!seen.has(localPath)) {
          seen.add(localPath);
          accepted.push(localPath);
        }
        continue;
      }
      rejected.push(raw);
      continue;
    }

    const normalized = path.posix.normalize(raw.replaceAll('\\', '/')).normalize('NFC');
    if (!seen.has(normalized)) {
      seen.add(normalized);
      accepted.push(normalized);
    }
  }

  return { accepted, rejected };
}

// 1. Разбор file:// URI с пробелом и кириллицей + дедупликация
const cyrillicUri = 'file:///tmp/%D0%BE%D1%82%D1%87%D1%91%D1%82%20%D0%B7%D0%B0%20%D0%BC%D0%B0%D0%B9.docx';
const cyrillicPath = '/tmp/отчёт за май.docx';
const result = parseLaunchTargets([
  '--new-window',
  cyrillicUri,
  cyrillicPath,
  'https://evil.example/payload.docx',
  'http://127.0.0.1:8080/remote.xlsx',
  'javascript:alert(1)',
]);

assert.deepEqual(result.accepted, ['/tmp/отчёт за май.docx'], 'file:// URI and plain path must deduplicate');
assert.equal(result.rejected.length, 3, 'all remote URLs must be rejected');

// 2. Проверка release/platforms.json
const platformsPath = path.join(rootDir, 'release/platforms.json');
const platformsData = JSON.parse(fs.readFileSync(platformsPath, 'utf8'));
assert.equal(platformsData.card, 'DT01');
assert.ok(Array.isArray(platformsData.platforms));
const ids = platformsData.platforms.map((p) => p.id).sort();
assert.deepEqual(ids, ['linux-x64', 'macos-arm64', 'windows-x64']);

// 3. Проверка apps/desktop/src-tauri/tauri.conf.json
const tauriConfPath = path.join(rootDir, 'apps/desktop/src-tauri/tauri.conf.json');
const tauriConf = JSON.parse(fs.readFileSync(tauriConfPath, 'utf8'));
assert.equal(tauriConf.identifier, 'com.vaulter.office');
assert.equal(tauriConf.app?.withGlobalTauri, false);
assert.ok(tauriConf.app?.security?.csp?.includes("connect-src 'none'"), 'CSP must block network connections');

console.log('DT01 smoke checks passed:', {
  accepted: result.accepted,
  rejectedCount: result.rejected.length,
  platforms: ids,
});
