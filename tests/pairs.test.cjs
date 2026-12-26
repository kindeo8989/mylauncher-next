// 두 곳에 같이 있어야 하는 값이 어긋나지 않았는지 파일을 읽어 글자로 맞대는 시험: `node --test`
// (CLAUDE.md "두 곳을 같이 고칠 것"의 짝. Rust 파일은 줄 번호가 아니라 이름(상수)으로만 찾는다)
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.join(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');
const RUST = 'src-tauri/src';

function rustFiles(dir) {
  const out = [];
  for (const e of fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true })) {
    const rel = `${dir}/${e.name}`;
    if (e.isDirectory()) out.push(...rustFiles(rel));
    else if (e.name.endsWith('.rs')) out.push(rel);
  }
  return out;
}
const allRust = (dir) => rustFiles(dir).map(read).join('\n');

// `NAME ... = [ ... ];` 또는 `NAME ... = &[ ... ];` 안의 글 (Rust)
function rustBlock(src, name) {
  const m = new RegExp(`${name}\\b[^=]*=\\s*&?\\[([\\s\\S]*?)\\];`).exec(src);
  assert.ok(m, `${name}을(를) 찾지 못했어요`);
  return m[1];
}
const strings = (text) => [...text.matchAll(/"([^"]*)"/g)].map((m) => m[1]);
const numbers = (text) => [...text.matchAll(/\d+/g)].map((m) => Number(m[0]));
const sorted = (a) => [...a].sort();

test('위쪽 줄 높이: theme.css --titlebar-height ↔ main.rs TITLEBAR_HEIGHT', () => {
  const css = /--titlebar-height:\s*(\d+)px/.exec(read('src/styles/theme.css'));
  const rs = /TITLEBAR_HEIGHT:\s*f64\s*=\s*(\d+)(?:\.\d+)?/.exec(read(`${RUST}/main.rs`));
  assert.ok(css && rs, '값을 찾지 못했어요');
  assert.strictEqual(Number(css[1]), Number(rs[1]));
});

test('업데이트 공개키: update/ ↔ installer net.rs', () => {
  const launcher = strings(rustBlock(read(`${RUST}/update/mod.rs`), 'UPDATE_PUBLIC_KEYS'));
  const installer = strings(rustBlock(read('installer/src-tauri/src/net.rs'), 'PUBLIC_KEYS'));
  assert.ok(launcher.length >= 1 && launcher.every((k) => /^MC[A-Za-z0-9+/]+=*$/.test(k)));
  assert.deepStrictEqual(installer, launcher);
});

test('서명 머리말: update/ ↔ installer net.rs (설치 파일·목록 둘 다)', () => {
  const launcher = allRust(`${RUST}/update`);
  const installer = read('installer/src-tauri/src/net.rs');
  for (const prefix of ['MyLauncher-Web update\\n', 'MyLauncher-Web manifest\\n']) {
    assert.ok(launcher.includes(`"${prefix}`), `런처에 ${prefix} 없음`);
    assert.ok(installer.includes(`"${prefix}`), `설치 프로그램에 ${prefix} 없음`);
  }
});

test('업데이트 허용 주소: update/ ↔ installer net.rs (저장소·Supabase·GitHub 호스트)', () => {
  const launcher = allRust(`${RUST}/update`);
  const installer = read('installer/src-tauri/src/net.rs');
  for (const name of ['SUPABASE_HOST', 'SUPABASE_RELEASES_PATH', 'RELEASES_REPO']) {
    const re = new RegExp(`const ${name}:\\s*&str\\s*=\\s*"([^"]+)"`);
    const a = re.exec(launcher);
    const b = re.exec(installer);
    assert.ok(a && b, `${name}을(를) 찾지 못했어요`);
    assert.strictEqual(b[1], a[1], name);
  }
  for (const host of ['"github.com"', '".githubusercontent.com"']) {
    assert.ok(launcher.includes(host), `런처에 ${host} 없음`);
    assert.ok(installer.includes(host), `설치 프로그램에 ${host} 없음`);
  }
});

test('Java 칸 JAVA_SLOTS: settings.rs ↔ GameSection.tsx ↔ InstanceSettings.tsx', () => {
  const rs = numbers(rustBlock(read(`${RUST}/game/config/settings.rs`), 'JAVA_SLOTS'));
  assert.ok(rs.length >= 1);
  for (const file of ['src/pages/settings/GameSection.tsx', 'src/pages/instances/InstanceSettings.tsx']) {
    const m = /const JAVA_SLOTS\s*=\s*\[([^\]]*)\]/.exec(read(file));
    assert.ok(m, `${file}에서 못 찾음`);
    assert.deepStrictEqual(numbers(m[1]), rs, file);
  }
});

test('진행 단계 이름: Rust 상수 ↔ playFlow.ts STAGE_HINT', () => {
  const flow = read('src/lib/play/playFlow.ts');
  const hint = /STAGE_HINT\s*=\s*\{([\s\S]*?)\n\};/.exec(flow);
  assert.ok(hint, 'STAGE_HINT를 찾지 못했어요');
  const keys = [...hint[1].matchAll(/^\s*'([^']+)'\s*:/gm)].map((m) => m[1]);
  assert.ok(keys.length >= 5);
  const rust = allRust(RUST);
  // 화면이 아는 단계 이름은 Rust 어딘가에 같은 글자로 있어야 한다
  for (const key of keys) assert.ok(rust.includes(key), `Rust에 "${key}" 없음`);
  // 플레이 바에 보이는 핵심 단계 상수는 화면도 알아야 한다 (그 밖의 단계는 힌트 없이 이름만 보여도 된다)
  for (const name of ['STAGE_GAME', 'STAGE_FORGE', 'STAGE_JAVA', 'TOGETHER_STAGE']) {
    const m = new RegExp(`const ${name}\\s*:\\s*&str\\s*=\\s*"([^"]+)"`).exec(rust);
    assert.ok(m, `Rust에 ${name} 없음`);
    assert.ok(keys.includes(m[1]), `playFlow.ts STAGE_HINT에 '${m[1]}' 없음`);
  }
});

test('인터넷을 기다리는 글: download.rs NET_WAIT_TEXT ↔ installTrack.ts NET_WAIT', () => {
  const rust = /NET_WAIT_TEXT: &str = "([^"]+)"/.exec(read(`${RUST}/game/setup/download.rs`))?.[1];
  assert.ok(rust);
  assert.equal(/NET_WAIT = '([^']+)'/.exec(read('src/lib/instances/installTrack.ts'))?.[1], rust);
});

test('시간대 이름: settings.rs LOOK_PERIODS ↔ lookTime.ts PERIODS', () => {
  const rs = strings(rustBlock(read(`${RUST}/game/config/settings.rs`), 'LOOK_PERIODS'));
  const m = /export const PERIODS\s*=\s*\[([^\]]*)\]/.exec(read('src/lib/settings/lookTime.ts'));
  assert.ok(m);
  const ts = [...m[1].matchAll(/'([^']+)'/g)].map((x) => x[1]);
  assert.deepStrictEqual(ts, rs);
});

// 화면 CSP(csp·devCsp)의 img-src 호스트 목록
function imgSrcHosts(csp) {
  const m = /img-src([^;]*)/.exec(csp);
  assert.ok(m, 'img-src 없음');
  return m[1].trim().split(/\s+/);
}

test('사진 서버: tauri.conf.json img-src ↔ richText.tsx IMAGE_HOSTS', () => {
  const conf = JSON.parse(read('src-tauri/tauri.conf.json'));
  const csp = imgSrcHosts(conf.app.security.csp);
  const dev = imgSrcHosts(conf.app.security.devCsp);
  assert.deepStrictEqual(sorted(dev), sorted(csp), 'csp와 devCsp의 img-src가 다름');
  const hosts = csp.filter((s) => s.startsWith('https://')).map((s) => s.slice('https://'.length));
  // 디스코드는 서버 전체가 아니라 소개 위젯 사진만 (lib/discordWidget.ts가 주소를 따로 검사)
  const WIDGET_ONLY = ['discord.com', 'discordapp.com'];
  const m = /const IMAGE_HOSTS\s*=\s*new Set\(\[([^\]]*)\]\)/.exec(read('src/lib/richText.tsx'));
  assert.ok(m, 'IMAGE_HOSTS를 찾지 못했어요');
  const ts = [...m[1].matchAll(/'([^']+)'/g)].map((x) => x[1]);
  assert.deepStrictEqual(sorted(hosts.filter((h) => !WIDGET_ONLY.includes(h))), sorted(ts));
  for (const h of WIDGET_ONLY) assert.ok(hosts.includes(h), `${h}가 img-src에 없음`);
  // Rust의 대표 사진 서버(packs/detail.rs)는 화면이 허용한 곳의 일부여야 한다
  const rsHosts = strings(rustBlock(read(`${RUST}/packs/detail.rs`), 'IMAGE_HOSTS'));
  for (const h of rsHosts) assert.ok(ts.includes(h), `detail.rs의 ${h}가 richText에 없음`);
});

test('홈 배경 주소 mlbg: background.rs ↔ tauri.conf.json csp·devCsp', () => {
  const scheme = /const SCHEME_URL:\s*&str\s*=\s*"([^"]+)"/.exec(read(`${RUST}/home/background.rs`));
  assert.ok(scheme, 'SCHEME_URL을 찾지 못했어요');
  const conf = JSON.parse(read('src-tauri/tauri.conf.json'));
  const count = (s) => s.split(scheme[1]).length - 1;
  assert.ok(count(conf.app.security.csp) >= 1, 'csp에 없음');
  assert.ok(count(conf.app.security.devCsp) >= 1, 'devCsp에 없음');
  assert.strictEqual(count(conf.app.security.csp), count(conf.app.security.devCsp));
});

test('홈 배경 설정 칸 homeBg*: settings.rs ↔ settingsStore.ts', () => {
  const rs = new Set([...read(`${RUST}/game/config/settings.rs`).matchAll(/"(homeBg\w*)"\s*:/g)].map((m) => m[1]));
  const ts = new Set([...read('src/lib/settings/settingsStore.ts').matchAll(/^\s*(homeBg\w*)\??\s*:/gm)].map((m) => m[1]));
  assert.ok(rs.size >= 8 && ts.size >= 8);
  assert.deepStrictEqual(sorted(ts), sorted(rs));
});

test('환경 변수·창 크기 규칙: hooks.rs·settings.rs ↔ lib/settings/dropped.ts', () => {
  const rs = read(`${RUST}/game/play/hooks.rs`);
  const ts = read('src/lib/settings/dropped.ts');
  const names = /BLOCKED_ENV = \[([^\]]*)\]/.exec(ts);
  const rsNames = /BLOCKED_ENV:[^=]*=\s*\[([^\]]*)\]/.exec(rs);
  assert.ok(names && rsNames, 'BLOCKED_ENV를 찾지 못했어요');
  assert.deepStrictEqual([...names[1].matchAll(/'([^']+)'/g)].map((m) => m[1]), strings(rsNames[1]));
  for (const k of ['MAX_ENV_LINES', 'MAX_ENV_VALUE']) {
    const a = new RegExp(`${k}: usize = (\\d+)`).exec(rs);
    const b = new RegExp(`${k} = (\\d+)`).exec(ts);
    assert.ok(a && b, k);
    assert.strictEqual(a[1], b[1], k);
  }
  for (const k of ['width', 'height']) {
    const a = new RegExp(`"${k}": clamp_int\\(&g\\("${k}"\\), (\\d+), (\\d+)`).exec(read(`${RUST}/game/config/settings.rs`));
    const b = new RegExp(`${k}: \\{ name: '[^']+', min: (\\d+), max: (\\d+)`).exec(ts);
    assert.ok(a && b, k);
    assert.deepStrictEqual([a[1], a[2]], [b[1], b[2]], k);
  }
});
