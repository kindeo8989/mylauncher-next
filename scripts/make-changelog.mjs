// 릴리스 패치노트(changelog.json)를 만든다. 릴리스할 때마다 설치 파일·.sig·latest.yml과 같이 올린다 (런처가 최신 릴리스의 이 파일을 읽는다).
// 실행: node scripts/make-changelog.mjs [버전]     결과: dist-release/changelog.json, dist-release/release-notes.md (릴리스 설명으로 쓴다)
// 이번 버전의 docs/release-notes/release-notes-<버전>.md ("## 바뀐 점" 아래 줄, <!-- title: -->, <!-- date: -->)를 읽어서,
// 지금 공개된 최신 릴리스의 changelog.json(지난 버전 기록)에 넣거나 같은 버전이면 바꿔서 하나로 만든다.
import fs from 'node:fs';
import path from 'node:path';

const projectDir = path.resolve(import.meta.dirname, '..');
const conf = JSON.parse(fs.readFileSync(path.join(projectDir, 'src-tauri', 'tauri.conf.json'), 'utf8'));
const version = process.argv[2] || conf.version;
// 지난 기록은 고정 위치(update-manifest 릴리스)에서 받는다. 아직 없으면(처음) 옛 위치(최신 릴리스에 붙은 파일)에서 이어 간다.
const BASE_URLS = process.env.CHANGELOG_BASE
  ? [process.env.CHANGELOG_BASE]
  : [
      'https://github.com/kindeo8989/mylauncher-next-releases/releases/download/update-manifest/changelog.json',
      'https://github.com/kindeo8989/mylauncher-next-releases/releases/latest/download/changelog.json',
    ];

const file = path.join(projectDir, 'docs', 'release-notes', `release-notes-${version}.md`);
if (!fs.existsSync(file)) throw new Error(`docs/release-notes/release-notes-${version}.md 가 없어요. 이번 버전의 패치노트를 먼저 써 주세요.`);
const text = fs.readFileSync(file, 'utf8').replace(/\r\n?/g, '\n');
const title = /<!--\s*title:\s*(.+?)\s*-->/.exec(text)?.[1];
const date = /<!--\s*date:\s*(\d{4}-\d{2}-\d{2})\s*-->/.exec(text)?.[1];
if (!date) throw new Error('설명 파일에 <!-- date: YYYY-MM-DD --> 줄이 없어요.');
const lines = text.replace(/<!--[\s\S]*?-->/g, '').split('\n');
const start = lines.findIndex((l) => /^#{1,6}\s*바뀐 점\s*$/.test(l.trim()));
if (start === -1) throw new Error('"## 바뀐 점" 제목이 없어요.');
const rest = lines.slice(start + 1);
const end = rest.findIndex((l) => /^#{1,6}\s/.test(l.trim()));
const changes = (end === -1 ? rest : rest.slice(0, end)).map((l) => l.replace(/^\s*[-*•]\s+/, '').trim()).filter(Boolean);
if (changes.length === 0) throw new Error('"## 바뀐 점" 아래 내용이 없어요.');

let base;
let lastStatus = 'none';
for (const url of BASE_URLS) {
  if (!/^https:/.test(url)) {
    base = JSON.parse(fs.readFileSync(url, 'utf8')); // 시험·이어 만들기용: 로컬 파일
    break;
  }
  const res = await fetch(url);
  lastStatus = res.status;
  if (res.ok) {
    base = await res.json();
    break;
  }
}
if (!base) throw new Error(`지난 changelog.json을 받지 못했어요 (${lastStatus}). 지난 기록 없이 새로 만들면 옛 내용이 사라져서 멈췄어요.`);
const versions = (base.versions || []).filter((v) => v.version !== version);
versions.push({ version, date, ...(title ? { title } : {}), changes });
const num = (v) => v.split('-')[0].split('.').map(Number);
versions.sort((a, b) => {
  const [x, y] = [num(b.version), num(a.version)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] - y[i];
  return 0;
});

const out = path.join(projectDir, 'dist-release');
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, 'changelog.json'), `${JSON.stringify({ versions }, null, 2)}\n`);
// 릴리스 설명: 제목 줄(# ...)만 빼고 그대로 쓴다.
fs.writeFileSync(path.join(out, 'release-notes.md'), text.replace(/<!--[\s\S]*?-->\n?/g, '').replace(/^#\s.*\n+/, ''));
console.log(`(올릴 곳: 이번 버전 릴리스, update-manifest 릴리스, Supabase releases 버킷 — 셋 다)`);
console.log(`changelog.json 만듦: ${versions.length}개 버전, 맨 위 ${versions[0].version}`);
