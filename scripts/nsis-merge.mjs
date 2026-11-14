// 설치 프로그램 틀(src-tauri/nsis/installer.nsi) 관리. 이 틀은 Tauri 기본 틀을 복사해서 몇 군데만 고친 것이다 (docs/nsis-template.md).
// Tauri CLI를 올리면 기본 틀이 바뀔 수 있어서, "우리 틀 + 옛 기본 틀 + 새 기본 틀"을 합쳐 우리가 고친 곳을 새 틀에 다시 넣는다.
//
//   node scripts/nsis-merge.mjs --status          지금 틀이 보관된 기본 틀과 얼마나 다른지(우리가 고친 줄 수) 보여 준다
//   node scripts/nsis-merge.mjs <새 CLI 버전>       예: 2.13.0 → 새 기본 틀을 받아 합친 결과를 installer.nsi.merged에 만든다 (충돌 수 표시)
//   node scripts/nsis-merge.mjs --accept <새 버전>   합친 결과를 installer.nsi로 쓰고 새 기본 틀을 보관한다 (충돌 표시 <<<<<<<가 남아 있으면 거부)
// 새 기본 틀을 파일로 직접 주려면 NSIS_NEW_BASE=<경로> (시험용). 합치기는 git merge-file을 쓴다.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const nsisDir = path.resolve(import.meta.dirname, '..', 'src-tauri', 'nsis');
const ours = path.join(nsisDir, 'installer.nsi');
const baseDir = path.join(nsisDir, 'base');
const BASE_RE = /^installer\.nsi\.tauri-cli-v(\d+\.\d+\.\d+)$/;
const URL = (v) => `https://raw.githubusercontent.com/tauri-apps/tauri/tauri-cli-v${v}/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi`;

const norm = (t) => t.replace(/\r\n/g, '\n');
const current = () => {
  const files = fs.readdirSync(baseDir).filter((f) => BASE_RE.test(f));
  if (files.length !== 1) throw new Error(`src-tauri/nsis/base에는 기본 틀이 정확히 하나 있어야 해요 (지금 ${files.length}개).`);
  return { file: path.join(baseDir, files[0]), version: BASE_RE.exec(files[0])[1] };
};
const countDiff = (a, b) => {
  const tmp = fs.mkdtempSync(path.join(process.env.TEMP || '/tmp', 'nsis-'));
  fs.writeFileSync(path.join(tmp, 'a'), norm(fs.readFileSync(a, 'utf8')));
  fs.writeFileSync(path.join(tmp, 'b'), norm(fs.readFileSync(b, 'utf8')));
  const r = spawnSync('git', ['diff', '--no-index', '--numstat', path.join(tmp, 'a'), path.join(tmp, 'b')], { encoding: 'utf8' });
  fs.rmSync(tmp, { recursive: true, force: true });
  const m = /^(\d+)\s+(\d+)/.exec(r.stdout || '');
  return m ? { added: Number(m[1]), removed: Number(m[2]) } : { added: 0, removed: 0 };
};

const args = process.argv.slice(2);
if (args[0] === '--status' || args.length === 0) {
  const base = current();
  const d = countDiff(base.file, ours);
  console.log(`기본 틀: Tauri CLI ${base.version} 기준 · 우리가 고친 줄: 추가 ${d.added}줄, 삭제 ${d.removed}줄`);
  process.exit(0);
}

if (args[0] === '--accept') {
  const v = args[1];
  const merged = `${ours}.merged`;
  const newBase = path.join(baseDir, `installer.nsi.tauri-cli-v${v}.new`);
  if (!v || !fs.existsSync(merged) || !fs.existsSync(newBase)) throw new Error('먼저 node scripts/nsis-merge.mjs <새 버전>을 실행하세요.');
  if (/^(<<<<<<<|>>>>>>>)/m.test(fs.readFileSync(merged, 'utf8'))) throw new Error('installer.nsi.merged에 충돌 표시(<<<<<<<)가 남아 있어요. 직접 고친 뒤 다시 실행하세요.');
  const old = current();
  fs.copyFileSync(merged, ours);
  fs.renameSync(newBase, path.join(baseDir, `installer.nsi.tauri-cli-v${v}`));
  fs.rmSync(old.file);
  fs.rmSync(merged);
  console.log(`적용했어요. 기본 틀은 이제 Tauri CLI ${v} 기준이에요. 설치 파일을 만들어(npm run tauri build) 바로가기·진행 창이 그대로인지 확인하세요.`);
  process.exit(0);
}

const version = args[0];
if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('사용법: node scripts/nsis-merge.mjs --status | <새 CLI 버전 예: 2.13.0> | --accept <새 버전>');
const base = current();
const newBase = path.join(baseDir, `installer.nsi.tauri-cli-v${version}.new`);
if (process.env.NSIS_NEW_BASE) {
  fs.copyFileSync(process.env.NSIS_NEW_BASE, newBase);
} else {
  const res = await fetch(URL(version));
  if (!res.ok) throw new Error(`새 기본 틀을 받지 못했어요 (${res.status}): ${URL(version)}`);
  fs.writeFileSync(newBase, await res.text());
}
// git merge-file은 줄바꿈을 그대로 비교하므로 셋 다 LF로 맞춰서 합치고, 결과는 우리 파일의 줄바꿈으로 되돌린다.
const crlf = fs.readFileSync(ours, 'utf8').includes('\r\n');
const tmp = fs.mkdtempSync(path.join(process.env.TEMP || '/tmp', 'nsis-'));
const put = (name, text) => (fs.writeFileSync(path.join(tmp, name), norm(text)), path.join(tmp, name));
const [o, b, n] = [put('ours', fs.readFileSync(ours, 'utf8')), put('base', fs.readFileSync(base.file, 'utf8')), put('new', fs.readFileSync(newBase, 'utf8'))];
const r = spawnSync('git', ['merge-file', '-p', '-L', '우리 틀', '-L', `기본 틀 ${base.version}`, '-L', `기본 틀 ${version}`, o, b, n], { encoding: 'utf8' });
fs.rmSync(tmp, { recursive: true, force: true });
if (r.error || r.status === null || r.status < 0 || r.status > 127) throw new Error(`git merge-file 실패: ${r.error || r.stderr}`);
const out = crlf ? r.stdout.replace(/\n/g, '\r\n') : r.stdout;
fs.writeFileSync(`${ours}.merged`, out);
console.log(`합친 결과: src-tauri/nsis/installer.nsi.merged (충돌 ${r.status}곳)`);
console.log(r.status === 0 ? `충돌이 없어요. 확인한 뒤: node scripts/nsis-merge.mjs --accept ${version}` : `충돌 표시(<<<<<<<)가 있는 곳을 직접 고친 뒤: node scripts/nsis-merge.mjs --accept ${version}`);
