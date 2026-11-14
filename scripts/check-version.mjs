// 버전 숫자가 5곳에서 모두 같은지 검사한다. 어긋나면 오류로 끝난다 (npm test와 자동 시험(CI)에서 쓴다).
// 실행: node scripts/check-version.mjs [--root <폴더>]   → 맞추려면: node scripts/set-version.mjs <버전>
import fs from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
const rootIdx = args.indexOf('--root');
const root = rootIdx >= 0 ? path.resolve(args[rootIdx + 1]) : path.resolve(import.meta.dirname, '..');
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');

const found = {
  'package.json': JSON.parse(read('package.json')).version,
  'package-lock.json': JSON.parse(read('package-lock.json')).version,
  'package-lock.json(packages)': JSON.parse(read('package-lock.json')).packages[''].version,
  'src-tauri/tauri.conf.json': JSON.parse(read('src-tauri/tauri.conf.json')).version,
  'src-tauri/Cargo.toml': /^\[package\]\r?\nname = "[^"]+"\r?\nversion = "([^"]+)"/.exec(read('src-tauri/Cargo.toml'))?.[1],
  'src-tauri/Cargo.lock': /name = "mylauncher-next"\r?\nversion = "([^"]+)"/m.exec(read('src-tauri/Cargo.lock'))?.[1],
};
const versions = new Set(Object.values(found));
if (versions.size !== 1 || versions.has(undefined)) {
  console.error('버전이 곳곳에서 달라요:');
  for (const [file, v] of Object.entries(found)) console.error(`  ${file}: ${v}`);
  console.error('맞추려면: node scripts/set-version.mjs <버전>');
  process.exit(1);
}
console.log(`버전 일치: ${[...versions][0]} (${Object.keys(found).length}곳)`);
