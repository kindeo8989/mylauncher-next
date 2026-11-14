// 버전 숫자를 한 번에 바꾼다. 실행: node scripts/set-version.mjs <새 버전> [--root <폴더>]
// 바꾸는 곳 5개: package.json, package-lock.json, src-tauri/tauri.conf.json, src-tauri/Cargo.toml, src-tauri/Cargo.lock(mylauncher-next 항목).
// 파일 모양(줄바꿈·들여쓰기)은 그대로 두고 버전 글자만 바꾼다. 어긋났는지는 scripts/check-version.mjs가 본다.
import fs from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
const rootIdx = args.indexOf('--root');
const root = rootIdx >= 0 ? path.resolve(args[rootIdx + 1]) : path.resolve(import.meta.dirname, '..');
const version = args.find((a, i) => !a.startsWith('--') && (rootIdx < 0 || i !== rootIdx + 1));
if (!version || !/^\d{1,6}\.\d{1,6}\.\d{1,6}(-[0-9A-Za-z.]{1,30})?$/.test(version)) {
  console.error('사용법: node scripts/set-version.mjs <버전 예: 1.0.11> [--root <폴더>]');
  process.exit(1);
}

// [파일, 바꿀 줄을 찾는 패턴(1번 그룹 앞부분 + 버전 + 3번 그룹 뒷부분)] — 파일에서 정확히 한 번만 맞아야 한다.
const targets = [
  ['package.json', /^(\{\r?\n  "name": "[^"]+",\r?\n  "version": ")[^"]+(")/],
  ['package-lock.json', /^(\{\r?\n  "name": "[^"]+",\r?\n  "version": ")[^"]+(")/],
  ['src-tauri/tauri.conf.json', /^(\{\r?\n  "[^"]+": "[^"]+",\r?\n  "productName": "[^"]+",\r?\n  "version": ")[^"]+(")/],
  ['src-tauri/Cargo.toml', /^(\[package\]\r?\nname = "[^"]+"\r?\nversion = ")[^"]+(")/],
  ['src-tauri/Cargo.lock', /(name = "mylauncher-next"\r?\nversion = ")[^"]+(")/m],
];

for (const [rel, re] of targets) {
  const file = path.join(root, rel);
  const before = fs.readFileSync(file, 'utf8');
  if (!re.test(before)) throw new Error(`${rel}: 버전 줄을 찾지 못했어요. 파일 모양이 바뀌었으면 이 스크립트의 패턴을 고쳐 주세요.`);
  let after = before.replace(re, `$1${version}$2`);
  // package-lock.json은 packages[""] 안에도 같은 버전이 한 번 더 있다
  if (rel === 'package-lock.json') {
    const inner = /("packages": \{\r?\n    "": \{\r?\n      "name": "[^"]+",\r?\n      "version": ")[^"]+(")/;
    if (!inner.test(after)) throw new Error('package-lock.json: packages[""] 버전 줄을 찾지 못했어요.');
    after = after.replace(inner, `$1${version}$2`);
  }
  if (after !== before) fs.writeFileSync(file, after);
  console.log(`${rel}: ${version}`);
}
