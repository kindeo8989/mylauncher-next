// 릴리스를 명령 하나로: 시험 → 설치 파일 빌드 → 서명 → 패치노트 → 업데이트 목록 → (원하면) GitHub에 올리기.
// 실행: npm run release -- <비밀키.pem> [stable|test] [--publish] [--skip-tests]
//  - --publish를 주지 않으면 파일만 만들고 올리지 않는다 (dist-release 폴더를 확인한 뒤 --publish로 다시 실행).
//  - 비밀키는 이 PC에서만 쓴다. GitHub에는 올리지 않는다.
//  - 올리는 순서: 버전 릴리스(설치 파일·서명·changelog.json) → 고정 릴리스 update-manifest(latest.json·서명·changelog.json).
//    앱은 update-manifest의 목록을 보고 업데이트하므로, 버전 릴리스가 먼저 있어야 한다.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const args = process.argv.slice(2);
const flags = new Set(args.filter((a) => a.startsWith('--')));
const [keyFile, channelArg] = args.filter((a) => !a.startsWith('--'));
const channel = channelArg || 'test';
const REPO = 'kindeo8989/mylauncher-releases';
const INSTALLER = 'MyLauncher-Web-Tauri-Setup.exe';

function fail(msg) {
  console.error(`\n중단: ${msg}`);
  process.exit(1);
}
if (!keyFile || !fs.existsSync(keyFile)) fail('사용법: npm run release -- <비밀키.pem> [stable|test] [--publish] [--skip-tests]');
if (!['stable', 'test'].includes(channel)) fail(`채널은 stable 또는 test만 됩니다: ${channel}`);

const version = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')).version;
// 시험판은 -beta.N, 정식은 숫자만. 숫자가 같으면 자동 업데이트가 "같은 버전"으로 보고 건너뛰기 때문이다.
if (channel === 'stable' && version.includes('-')) fail(`정식(stable)은 숫자만 써야 해요: ${version}. 시험판이면 채널을 test로 하세요.`);
if (channel === 'test' && !/-beta\.\d+$/.test(version)) fail(`시험판(test)은 버전 끝에 -beta.N이 필요해요 (예: 2.1.0-beta.1): ${version}`);
const notes = path.join(root, 'docs', 'release-notes', `release-notes-${version}.md`);
if (!fs.existsSync(notes)) fail(`패치노트 파일이 없어요. 먼저 써 주세요: ${notes}`);

// CurseForge 열쇠는 빌드할 때 설치 파일 안에 들어간다 (curseforge.rs의 option_env!). 없이 만들면 받는 사람 PC에서 CurseForge가 꺼진다.
// 열쇠 내용은 화면에 찍지 않는다. 규칙은 curseforge.rs의 clean_key와 같다 (20~200자, 보이는 ASCII 글자).
const cfKey = (process.env.CURSEFORGE_API_KEY || '').trim().replace(/^﻿/, '').trim();
if (!/^[\x21-\x7e]{20,200}$/.test(cfKey)) {
  fail('CURSEFORGE_API_KEY 환경 변수가 없거나 모양이 이상해요. 이 상태로 만들면 받는 사람의 CurseForge가 꺼져요.\n  PowerShell: $env:CURSEFORGE_API_KEY = "열쇠"  를 먼저 실행한 뒤 다시 하세요.');
}

// 명령을 실행하고, 실패하면 멈춘다. npm은 윈도우에서 cmd를 거쳐야 실행된다 (사용자가 준 값은 npm 명령에 넣지 않는다).
function run(title, cmd, cmdArgs, opts = {}) {
  console.log(`\n=== ${title} ===`);
  const r = cmd === 'npm' ? spawnSync('cmd', ['/c', 'npm', ...cmdArgs], { cwd: root, stdio: 'inherit' }) : spawnSync(cmd, cmdArgs, { cwd: root, stdio: 'inherit', ...opts });
  if (r.status !== 0) fail(`${title} 단계가 실패했어요.`);
}
const node = process.execPath;
const key = path.resolve(keyFile);

console.log(`버전 ${version} · 채널 ${channel} · ${flags.has('--publish') ? 'GitHub에 올림' : '파일만 만듦 (올리지 않음)'}`);
run('버전 숫자 확인', node, ['scripts/check-version.mjs']);
if (!flags.has('--skip-tests')) run('시험', 'npm', ['test']);
run('설치 파일 빌드', 'npm', ['run', 'tauri', 'build']);
run('설치 파일 서명', node, ['scripts/sign-update.mjs', key, version]);
run('패치노트 만들기', node, ['scripts/make-changelog.mjs']);
run('업데이트 목록 만들기', node, ['scripts/make-manifest.mjs', key, version, channel]);

const dist = path.join(root, 'dist-release');
// 아직 Electron판을 쓰는 사람용 파일(옛 이름 설치 파일·서명·latest.yml). 정식(stable) 릴리스에만 올린다.
// Electron판의 자동 업데이트는 "가장 새 정식 릴리스"에서 이 파일들을 찾는다. 빠지면 그 사람들은 옛 버전에 머문다 (sign-update.mjs가 만든다).
const LEGACY = channel === 'stable' ? ['MyLauncher-Web-Setup.exe', 'MyLauncher-Web-Setup.exe.sig', 'latest.yml'] : [];
const need = [INSTALLER, `${INSTALLER}.sig`, 'changelog.json', 'release-notes.md', 'latest.json', 'latest.json.sig', ...LEGACY];
const missing = need.filter((f) => !fs.existsSync(path.join(dist, f)));
if (missing.length) fail(`만들어지지 않은 파일이 있어요: ${missing.join(', ')}`);
const at = (f) => path.join(dist, f);

if (!flags.has('--publish')) {
  console.log(`\n파일을 만들었어요: ${dist}`);
  console.log('확인한 뒤 올리려면 같은 명령에 --publish를 붙여 다시 실행하세요. (--skip-tests를 같이 주면 시험을 건너뜁니다)');
  process.exit(0);
}

const tag = `v${version}`;
// 릴리스 제목: "v2.0.0 - 짧은 설명" (패치노트의 <!-- title: --> 줄). 맨 앞에 v를 꼭 붙인다 (태그·옛 릴리스 제목과 같게). 런처 이름은 붙이지 않는다
const noteTitle = /<!--\s*title:\s*(.+?)\s*-->/.exec(fs.readFileSync(notes, 'utf8'))?.[1];
const base = noteTitle ? `v${version} - ${noteTitle}` : `v${version}`;
const title = channel === 'stable' ? base : `${base} (시험판)`;
const files = [at(INSTALLER), at(`${INSTALLER}.sig`), at('changelog.json'), ...LEGACY.map(at)];
const create = ['release', 'create', tag, ...files, '--repo', REPO, '--title', title, '--notes-file', at('release-notes.md')];
if (channel !== 'stable') create.push('--prerelease');
// 같은 버전 릴리스가 이미 있으면(다시 빌드해서 올릴 때) 파일을 덮어쓰고 제목·설명을 바꾼다. 없으면 새로 만든다.
const exists = spawnSync('gh', ['release', 'view', tag, '--repo', REPO], { cwd: root, stdio: 'ignore' }).status === 0;
if (exists) {
  run(`같은 버전 릴리스 파일 덮어쓰기 (${tag})`, 'gh', ['release', 'upload', tag, ...files, '--repo', REPO, '--clobber']);
  run(`릴리스 제목·설명 고치기 (${tag})`, 'gh', ['release', 'edit', tag, '--repo', REPO, '--title', title, '--notes-file', at('release-notes.md')]);
} else {
  run(`버전 릴리스 올리기 (${tag})`, 'gh', create);
}

// 고정 릴리스 update-manifest가 없으면 한 번 만든다 (시험판 표시: 최신 릴리스로 잡히지 않게)
const has = spawnSync('gh', ['release', 'view', 'update-manifest', '--repo', REPO], { cwd: root, stdio: 'ignore' });
if (has.status !== 0) run('update-manifest 릴리스 만들기', 'gh', ['release', 'create', 'update-manifest', '--repo', REPO, '--title', '업데이트 목록 (앱이 읽는 파일)', '--notes', '앱이 업데이트를 확인할 때 읽는 서명된 목록입니다. 지우지 마세요.', '--prerelease']);
run('업데이트 목록 올리기', 'gh', ['release', 'upload', 'update-manifest', at('latest.json'), at('latest.json.sig'), at('changelog.json'), '--repo', REPO, '--clobber']);

console.log(`\n올리기 완료: https://github.com/${REPO}/releases/tag/${tag}`);
console.log('올린 직후 몇 분은 목록 주소가 404일 수 있어요. 확인: cd src-tauri && cargo test live_manifest -- --ignored --nocapture');
