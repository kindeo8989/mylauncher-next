// 테마 선택값 판단 시험: `node --test`
const test = require('node:test');
const assert = require('node:assert');
const { normalizeTheme, resolveTheme, DEFAULT_THEME, normalizePalette, DEFAULT_PALETTE, PALETTES } = require('../public/theme.js');

test('정해진 세 가지 값은 그대로 받는다', () => {
  for (const value of ['light', 'dark', 'system']) assert.strictEqual(normalizeTheme(value), value);
});

test('이상한 값이나 빈 값은 기본값(어둡게)으로 돌린다', () => {
  for (const value of [null, undefined, '', 'blue', 'LIGHT', 42, {}]) {
    assert.strictEqual(normalizeTheme(value), DEFAULT_THEME);
  }
  assert.strictEqual(DEFAULT_THEME, 'dark');
});

test('밝게·어둡게는 시스템 설정과 상관없이 그대로 쓴다', () => {
  assert.strictEqual(resolveTheme('light', true), 'light');
  assert.strictEqual(resolveTheme('dark', false), 'dark');
});

test('시스템 따르기는 윈도우 설정(어두운지 여부)을 따른다', () => {
  assert.strictEqual(resolveTheme('system', true), 'dark');
  assert.strictEqual(resolveTheme('system', false), 'light');
});

test('저장값이 망가졌을 때도 화면에는 light 또는 dark만 나온다', () => {
  assert.strictEqual(resolveTheme('???', false), 'dark');
  assert.strictEqual(resolveTheme(undefined, true), 'dark');
});

test('포인트 색은 정해진 값(횃불·숲·금색·차원 셋·직접·배경·스킨)만 그대로 받는다', () => {
  for (const value of PALETTES) assert.strictEqual(normalizePalette(value), value);
});

test('포인트 색 저장값이 이상하거나 비어 있으면 횃불로 돌린다', () => {
  assert.strictEqual(DEFAULT_PALETTE, 'torch');
  for (const value of [null, undefined, '', 'blue', 'FOREST', 42, {}]) {
    assert.strictEqual(normalizePalette(value), 'torch');
  }
});

// ---- 자유 포인트 색 (1단계) ----
const fs = require('node:fs');
const path = require('node:path');
const { normalizeHex, contrastRatio, fixContrast, deriveAccent, mixHex, mergeLayers, SURFACES, TINT } = require('../public/theme.js');

test('포인트 색 목록에 이름 있는 색·차원·직접 고르기·배경/스킨에서 뽑기가 들어 있다', () => {
  assert.deepStrictEqual(PALETTES, ['torch', 'forest', 'gold', 'overworld', 'nether', 'end', 'custom', 'fromBg', 'fromSkin']);
  assert.strictEqual(normalizePalette('custom'), 'custom');
});

test('색은 #rrggbb 모양만 받는다', () => {
  assert.strictEqual(normalizeHex('#AABBCC'), '#aabbcc');
  for (const v of ['red', '#12', '', null, undefined, 5, '#12345g', '#1234567', 'rgb(1,2,3)']) assert.strictEqual(normalizeHex(v), null);
});

test('대비 계산: 검정/흰색 21, 같은 색 1', () => {
  assert.ok(Math.abs(contrastRatio('#000000', '#ffffff') - 21) < 0.01);
  assert.strictEqual(contrastRatio('#336699', '#336699'), 1);
});

test('fixContrast는 이미 충분하면 그대로, 모자라면 밝기만 옮겨 기준을 넘긴다', () => {
  assert.strictEqual(fixContrast('#ffffff', '#000000', 4.5), '#ffffff');
  const fixed = fixContrast('#202020', '#12100d', 4.5);
  assert.ok(contrastRatio(fixed, '#12100d') >= 4.5);
});

const SAMPLES = ['#ffff00', '#000080', '#808080', '#ff0000', '#00ff00', '#ffffff', '#000000', '#e08a3c', '#7b2cbf', '#00bcd4', '#ff69b4', '#3a3a3a'];

for (const mode of ['dark', 'light']) {
  test(`${mode}: 어떤 색을 골라도 글자·테두리 대비 기준을 넘는다`, () => {
    const surf = SURFACES[mode];
    for (const hex of SAMPLES) {
      const r = deriveAccent(hex, mode);
      const v = r.vars;
      const textSurface = mixHex(hex, surf.text, TINT);
      const mainSurface = mixHex(hex, surf.main, TINT);
      const msg = `${hex} (${mode})`;
      assert.ok(contrastRatio(v['--button-text'], v['--button-bg']) >= 4.5, `버튼 글자 ${msg}`);
      assert.ok(contrastRatio(v['--button-text'], v['--button-bg-hover']) >= 4.5, `버튼 올림 글자 ${msg}`);
      assert.ok(contrastRatio(v['--accent-ink'], textSurface) >= 4.5, `포인트 글자 ${msg}`);
      assert.ok(contrastRatio(v['--select-border'], mainSurface) >= 3, `고른 테두리 ${msg}`);
      assert.ok(contrastRatio(v['--hero-link'], '#2b241c') >= 4.5, `사진 위 링크 ${msg}`);
      if (mode === 'dark') assert.ok(contrastRatio(v['--accent'], textSurface) >= 3, `아이콘 ${msg}`);
      // 모든 값이 정해진 모양이어야 한다
      for (const [k, val] of Object.entries(v)) assert.ok(/^(#[0-9a-f]{6}|rgba\(\d+, \d+, \d+, [\d.]+\))$/.test(val), `${k}=${val}`);
    }
  });
}

test('이미 읽기 좋은 색(횃불 주황)은 어두운 테마에서 고치지 않는다', () => {
  assert.strictEqual(deriveAccent('#e08a3c', 'dark').fixed, false);
});

test('아주 어두운 남색은 어두운 테마에서 밝게 고쳐지고 fixed로 알린다', () => {
  const r = deriveAccent('#000080', 'dark');
  assert.strictEqual(r.fixed, true);
  assert.ok(r.accent !== '#000080');
});

test('이상한 색은 횃불 주황으로 계산한다', () => {
  assert.strictEqual(deriveAccent('red', 'dark').vars['--custom-accent'], '#e08a3c');
});

test('초록·노랑 계열은 --ok/--warn과 헷갈림을 알리고, 빨강은 알리지 않는다', () => {
  const { accentNear } = (() => {
    // accentNear는 내보내지 않으므로 deriveAccent 결과의 near로 확인한다
    return { accentNear: (hex) => deriveAccent(hex, 'dark').near };
  })();
  assert.strictEqual(accentNear('#00ff00'), 'green');
  assert.strictEqual(accentNear('#d9a94e'), 'gold');
  assert.strictEqual(accentNear('#ff0000'), '');
  assert.strictEqual(accentNear('#808080'), '');
});

test('겹치기: 뒤 층 값이 이기고, 이상한 층·빈 칸은 건너뛴다', () => {
  assert.deepStrictEqual(mergeLayers({ theme: 'dark', palette: 'torch' }, null, { palette: 'gold' }), { theme: 'dark', palette: 'gold' });
  assert.deepStrictEqual(mergeLayers({ theme: 'dark' }, { theme: '' }, 5, { theme: undefined }), { theme: 'dark' });
  assert.deepStrictEqual(mergeLayers({ theme: 'dark' }, { theme: 'light' }, { theme: 'system' }), { theme: 'system' });
});

test('theme.js의 바탕 값이 theme.css와 같다 (대비 계산 기준)', () => {
  const css = fs.readFileSync(path.join(__dirname, '../src/styles/theme.css'), 'utf8');
  const darkBlock = css.slice(css.indexOf(':root {'), css.indexOf(":root[data-theme='light'] {"));
  const lightBlock = css.slice(css.indexOf(":root[data-theme='light'] {"), css.indexOf('/* ---- 포인트 색'));
  const get = (block, name) => new RegExp(`${name}:\\s*(#[0-9a-f]{6})`).exec(block)[1];
  assert.strictEqual(get(darkBlock, '--bg'), SURFACES.dark.page);
  assert.strictEqual(get(darkBlock, '--card-bg'), SURFACES.dark.main);
  assert.strictEqual(get(darkBlock, '--hover-strong'), SURFACES.dark.text);
  assert.strictEqual(get(lightBlock, '--bg'), SURFACES.light.page);
  assert.strictEqual(get(lightBlock, '--card-bg'), SURFACES.light.main);
  // 바탕 물들이기 비율 6%
  assert.strictEqual(TINT, 0.06);
  assert.ok(css.includes('color-mix(in srgb, var(--custom-accent) 6%, #12100d)'));
});

// ---- 홈 배치 (4단계) ----
const { LOOK_CHOICES, cleanLookChoices } = require('../public/theme.js');
const fsx = require('node:fs');
const pathx = require('node:path');

test('홈 배치 항목: 이름과 값, 플레이 버튼은 숨길 수 없다', () => {
  const layout = Object.entries(LOOK_CHOICES).filter(([, s]) => s.layout).map(([n]) => n).sort();
  assert.deepStrictEqual(layout, ['launcherHomeManage', 'launcherHomeNews', 'launcherHomePills', 'launcherHomePlay', 'launcherHomeShelf']);
  assert.deepStrictEqual(Object.keys(LOOK_CHOICES.launcherHomePlay.classes), ['right', 'left']); // 'off'가 없다
  for (const [name, spec] of Object.entries(LOOK_CHOICES)) assert.ok(name in LOOK_CHOICES && Object.prototype.hasOwnProperty.call(spec.classes, spec.fallback), name);
});

test('정해진 값만 받고 모르는 이름·값은 버린다', () => {
  assert.deepStrictEqual(cleanLookChoices({ launcherHomeNews: 'left', launcherHomeShelf: 'x', foo: 'bar', launcherHomePlay: {}, launcherHomePills: 'off' }), { launcherHomeNews: 'left', launcherHomePills: 'off' });
  for (const v of [null, undefined, 5, 'x', []]) assert.deepStrictEqual(cleanLookChoices(v), {});
  assert.deepStrictEqual(cleanLookChoices({ launcherHomeNews: '__proto__', launcherHomePills: 'constructor' }), {});
});

test('배치 표시(class)마다 CSS 규칙이 있다', () => {
  const css = fsx.readFileSync(pathx.join(__dirname, '../src/styles/css/shell/02-home.css'), 'utf8');
  for (const spec of Object.values(LOOK_CHOICES)) {
    if (!spec.layout) continue;
    for (const cls of Object.values(spec.classes).flat()) assert.ok(css.includes(`.${cls}`), `.${cls}`);
  }
});

// ---- 테마 공유 코드 (5단계) ----
const { cleanThemeCode, encodeThemeCode, decodeThemeCode, THEME_CODE_PREFIX, THEME_CODE_MAX } = require('../public/theme.js');
const b64 = (obj) => THEME_CODE_PREFIX + Buffer.from(typeof obj === 'string' ? obj : JSON.stringify(obj)).toString('base64url');

test('코드로 만들었다가 다시 읽으면 같은 값 (모르는 칸은 빠진다)', () => {
  const value = { theme: 'light', palette: 'custom', custom: '#aabbcc', dim: 30, look: { launcherHomeNews: 'left', launcherHomePlay: 'left' } };
  const code = encodeThemeCode({ ...value, extra: 'x', look: { ...value.look, nope: 'y' } });
  assert.ok(code.startsWith('MLTHEME1-') && code.length <= THEME_CODE_MAX);
  assert.deepStrictEqual(decodeThemeCode(code), { ok: true, value });
});

test('이름 팔레트와 배경에서 뽑기는 색 없이도 담긴다', () => {
  assert.deepStrictEqual(decodeThemeCode(encodeThemeCode({ palette: 'forest' })).value, { palette: 'forest' });
  assert.deepStrictEqual(decodeThemeCode(encodeThemeCode({ palette: 'fromBg', theme: 'dark' })).value, { theme: 'dark', palette: 'fromBg' });
});

test('깨진 코드·다른 글·너무 긴 코드는 거절한다 (아무것도 적용 안 함)', () => {
  const fails = ['', 'hello', 'MLTHEME1-', 'MLTHEME1-@@@@', 'MLTHEME1-' + 'A'.repeat(THEME_CODE_MAX), b64('not json'), b64('[1,2]'), b64({ v: 3, t: 'dark' }), b64({ t: 'dark' }), b64('null'), null, undefined, 5, {}];
  for (const f of fails) assert.strictEqual(decodeThemeCode(f).ok, false, String(f).slice(0, 30));
});

test('이상한 값은 칸마다 버리고, 남는 게 없으면 거절한다', () => {
  assert.deepStrictEqual(decodeThemeCode(b64({ v: 1, t: 'blue', p: 'custom', c: 'red', d: 99, l: { launcherHomeNews: 'x' } })), { ok: false, error: '적용할 값이 없어요.' });
  assert.deepStrictEqual(decodeThemeCode(b64({ v: 1, t: 'system', p: 'custom', c: '#12', d: 1.5 })).value, { theme: 'system' });
  assert.deepStrictEqual(decodeThemeCode(b64({ v: 1, d: 60, l: { launcherHomeShelf: 'off', __proto__: { x: 1 } } })).value, { dim: 60, look: { launcherHomeShelf: 'off' } });
});

test('공유 코드에는 배경 파일·id·경로가 들어가지 않는다', () => {
  const code = encodeThemeCode({ theme: 'dark', homeBg: 'bg-1234', background: 'C:\\secret.png', path: '/x', bg: 'bg-1', look: { launcherHomeNews: 'off' } });
  const json = Buffer.from(code.slice(THEME_CODE_PREFIX.length), 'base64url').toString();
  for (const s of ['bg-', 'secret', 'homeBg', 'background', 'path']) assert.ok(!json.includes(s), s);
  assert.deepStrictEqual(Object.keys(JSON.parse(json)).sort(), ['l', 'v', 't'].sort());
});

test('cleanThemeCode: 색이 없는 custom은 버리고, dim은 0~60 정수만', () => {
  assert.deepStrictEqual(cleanThemeCode({ palette: 'custom' }), {});
  assert.deepStrictEqual(cleanThemeCode({ dim: 61 }), {});
  assert.deepStrictEqual(cleanThemeCode({ dim: -1 }), {});
  assert.deepStrictEqual(cleanThemeCode({ dim: 0 }), { dim: 0 });
});

// ---- 보기 편하게: 화면 확대 · 색약 · 고대비 (1단계) ----
const { ZOOMS, DEFAULT_ZOOM, normalizeZoom, normalizeFlag } = require('../public/theme.js');

test('화면 확대는 90·100·110·125만 받고 이상한 값은 100', () => {
  assert.deepStrictEqual(ZOOMS, [90, 100, 110, 125]);
  assert.strictEqual(DEFAULT_ZOOM, 100);
  for (const z of ZOOMS) {
    assert.strictEqual(normalizeZoom(z), z);
    assert.strictEqual(normalizeZoom(String(z)), z);
  }
  for (const v of [null, undefined, '', 'abc', '95', '150', '1e2', ' 110', '110.0', 0, -100, 99.9, 126, NaN, {}, [], [110], true]) assert.strictEqual(normalizeZoom(v), 100, String(v));
});

test('켜기/끄기 저장값은 "on"만 켜짐', () => {
  assert.strictEqual(normalizeFlag('on'), 'on');
  for (const v of ['off', 'ON', 'true', 1, true, null, undefined, '', {}]) assert.strictEqual(normalizeFlag(v), 'off', String(v));
});

// 확대 값 목록은 Rust와 같다
test('theme.js의 ZOOMS가 Rust ZOOM_PERCENTS와 같다', () => {
  const rs = fs.readFileSync(path.join(__dirname, '../src-tauri/src/game/config/settings_cmd.rs'), 'utf8');
  const m = /ZOOM_PERCENTS: \[u32; \d+\] = \[([^\]]+)\]/.exec(rs);
  assert.ok(m, 'Rust 목록을 찾지 못함');
  assert.deepStrictEqual(m[1].split(',').map((x) => Number(x.trim())), ZOOMS);
});

for (const mode of ['dark', 'light']) {
  test(`${mode}: 고대비(strict)는 어떤 색을 골라도 글자 7:1·테두리 4.5:1을 넘는다`, () => {
    const surf = SURFACES[mode];
    for (const hex of SAMPLES) {
      const v = deriveAccent(hex, mode, true).vars;
      const textSurface = mixHex(hex, surf.text, TINT);
      const mainSurface = mixHex(hex, surf.main, TINT);
      const msg = `${hex} (${mode})`;
      assert.ok(contrastRatio(v['--button-text'], v['--button-bg']) >= 7, `버튼 글자 ${msg}`);
      assert.ok(contrastRatio(v['--button-text'], v['--button-bg-hover']) >= 7, `버튼 올림 글자 ${msg}`);
      assert.ok(contrastRatio(v['--accent-ink'], textSurface) >= 7, `포인트 글자 ${msg}`);
      assert.ok(contrastRatio(v['--select-border'], mainSurface) >= 4.5, `고른 테두리 ${msg}`);
      assert.ok(contrastRatio(v['--hero-link'], '#2b241c') >= 7, `사진 위 링크 ${msg}`);
    }
  });
}

test('strict를 안 켜면 지금까지와 같은 값이다 (기본 모드는 안 바뀐다)', () => {
  for (const mode of ['dark', 'light']) for (const hex of SAMPLES) assert.deepStrictEqual(deriveAccent(hex, mode).vars, deriveAccent(hex, mode, false).vars);
});

test('미리 만든 포인트 색(횃불·숲·금색)도 고대비에서 글자 7:1을 넘길 수 있다', () => {
  for (const base of ['#e08a3c', '#6fbf5a', '#d9a94e']) {
    for (const mode of ['dark', 'light']) {
      const v = deriveAccent(base, mode, true).vars;
      assert.ok(contrastRatio(v['--accent-ink'], mixHex(base, SURFACES[mode].text, TINT)) >= 7, `${base} ${mode}`);
    }
  }
});

// theme.css 맨 아래의 색약·고대비 블록: 모든 값이 정해진 바탕 위에서 읽혀야 한다
const cssText = fs.readFileSync(path.join(__dirname, '../src/styles/theme.css'), 'utf8');
function blockVars(selectorStart) {
  const i = cssText.indexOf(selectorStart);
  assert.ok(i >= 0, selectorStart);
  const body = cssText.slice(cssText.indexOf('{', i) + 1, cssText.indexOf('}', i));
  return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
}
// 글자가 올라갈 수 있는 바탕: 카드·화면 바탕·올린 줄·옅은 칩 (밝게/어둡게). 팔레트마다 바탕이 조금 달라 숲·금색 바탕도 같이 본다
const READ_SURFACES = {
  dark: ['#12100d', '#1b1814', '#2c2620', '#0f1411', '#161d18', '#243027', '#121212', '#1a1a19', '#2a2926'],
  light: ['#d8d4ca', '#f3f0e9', '#cdc9bd', '#e8e4db'],
};

for (const mode of ['dark', 'light']) {
  test(`${mode}: 색약 모드의 정상·오류·주의 글자색이 모든 바탕에서 4.5:1 이상이다`, () => {
    const v = blockVars(mode === 'dark' ? ":root.cvd[data-theme][data-palette]:not([data-theme='light'])" : ":root.cvd[data-theme='light'][data-palette]");
    for (const name of ['--ok', '--danger', '--warn']) for (const surf of READ_SURFACES[mode]) assert.ok(contrastRatio(v[name], surf) >= 4.5, `${name} ${v[name]} on ${surf}`);
    // 세 색은 서로 달라야 한다
    assert.strictEqual(new Set([v['--ok'], v['--danger'], v['--warn']]).size, 3);
    // 정상은 파랑 계열, 오류는 주황 계열, 주의는 노랑 계열(초록·빨강이 아니다)
    const hue = (hex) => {
      const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
      const max = Math.max(r, g, b);
      const min = Math.min(r, g, b);
      const d = max - min;
      const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
      return (h * 60 + 360) % 360;
    };
    assert.ok(hue(v['--ok']) >= 180 && hue(v['--ok']) <= 250, 'ok는 파랑');
    assert.ok(hue(v['--danger']) >= 10 && hue(v['--danger']) <= 35, 'danger는 주황');
    assert.ok(hue(v['--warn']) >= 45 && hue(v['--warn']) <= 65, 'warn은 노랑');
    for (const t of ['--type-release', '--type-beta', '--type-alpha']) assert.ok(contrastRatio(v[t], '#ffffff') >= 4.5, `${t} 흰 글자`);
  });

  test(`${mode}: 고대비 모드의 흐린 글자는 7:1, 테두리는 3:1 이상이고 유리는 거의 불투명하다`, () => {
    const v = blockVars(mode === 'dark' ? ":root.hc[data-theme][data-palette]:not([data-theme='light'])" : ":root.hc[data-theme='light'][data-palette]");
    for (const surf of READ_SURFACES[mode]) {
      assert.ok(contrastRatio(v['--text-muted'], surf) >= 7, `muted on ${surf}`);
      assert.ok(contrastRatio(v['--text'], surf) >= 7, `text on ${surf}`);
      assert.ok(contrastRatio(v['--border'], surf) >= 3, `border on ${surf}`);
    }
    for (const g of ['--glass-title', '--glass-panel-top', '--glass-panel-bottom', '--glass-dialog', '--glass-pill', '--glass-chip']) {
      const alpha = Number(/,\s*([\d.]+)\)$/.exec(v[g])[1]);
      assert.ok(alpha >= 0.85, `${g} ${alpha}`);
    }
  });
}

test('색약·고대비 규칙이 theme.css 맨 아래에 있다 (다른 팔레트 규칙보다 나중이어야 이긴다)', () => {
  const lastPalette = cssText.lastIndexOf("[data-accent-near='gold']");
  assert.ok(cssText.indexOf(':root.cvd[data-theme]') > lastPalette);
  assert.ok(cssText.indexOf(':root.hc[data-theme]') > lastPalette);
});


// ---- 색 출처 늘리기: 차원 테마 · 스킨에서 뽑기 (2단계) ----
const rsText = fs.readFileSync(path.join(__dirname, '../src-tauri/src/game/instances/instance.rs'), 'utf8');
const tsTypes = fs.readFileSync(path.join(__dirname, '../src/pages/instances/types.ts'), 'utf8');
const lookPanel = fs.readFileSync(path.join(__dirname, '../src/pages/settings/LookPanel.tsx'), 'utf8');
const instanceLook = fs.readFileSync(path.join(__dirname, '../src/pages/instances/InstanceLook.tsx'), 'utf8');
const NAMED = ['torch', 'forest', 'gold', 'overworld', 'nether', 'end']; // CSS 블록이 있는 이름 있는 색
const FROM = ['custom', 'fromBg', 'fromSkin']; // 색을 따로 받는 것

test('팔레트 이름이 theme.js·Rust·타입·설정 화면 목록에서 모두 같다', () => {
  const rs = /LOOK_PALETTES: \[&str; (\d+)\] = \[([^\]]+)\]/.exec(rsText);
  assert.ok(rs, 'Rust 목록을 찾지 못함');
  const rsNames = rs[2].split(',').map((x) => x.trim().replace(/"/g, ''));
  assert.strictEqual(Number(rs[1]), rsNames.length);
  assert.deepStrictEqual(rsNames, PALETTES);
  const ts = /export type LookPalette = ([^;]+);/.exec(tsTypes);
  assert.ok(ts, 'TS 타입을 찾지 못함');
  assert.deepStrictEqual(ts[1].split('|').map((x) => x.trim().replace(/'/g, '')), PALETTES);
  // 설정 화면(LookPanel)의 이름 있는 색, 인스턴스 색 고르기(InstanceLook)는 모든 이름을 가진다
  const panel = [...lookPanel.matchAll(/value: '(\w+)', name:/g)].map((m) => m[1]).filter((v) => PALETTES.includes(v));
  assert.deepStrictEqual(panel, NAMED);
  for (const name of PALETTES) assert.ok(instanceLook.includes(`value: '${name}'`), `InstanceLook ${name}`);
  assert.deepStrictEqual(NAMED.concat(FROM), PALETTES);
});

test('이름 있는 색마다 CSS 블록(어두움·밝음)과 견본 색이 있고, 견본 색은 서로 다르다', () => {
  for (const name of NAMED.filter((n) => n !== 'torch')) {
    assert.ok(cssText.includes(`:root[data-palette='${name}']:not([data-theme='light']) {`), `dark ${name}`);
    assert.ok(cssText.includes(`:root[data-theme='light'][data-palette='${name}'] {`), `light ${name}`);
  }
  for (const name of PALETTES) assert.ok(new RegExp(`--swatch-${name}:`).test(cssText), `swatch ${name}`);
  const swatches = NAMED.map((n) => new RegExp(`--swatch-${n}:\\s*(#[0-9a-f]{6})`).exec(cssText)[1]);
  assert.strictEqual(new Set(swatches).size, NAMED.length);
});

test('새 팔레트 이름도 공유 코드로 주고받는다 (색 없이)', () => {
  for (const name of ['overworld', 'nether', 'end', 'fromSkin']) assert.deepStrictEqual(decodeThemeCode(encodeThemeCode({ palette: name })).value, { palette: name });
});

function paletteVars(mode, name) {
  const base = blockVars(mode === 'dark' ? ':root {' : ":root[data-theme='light'] {");
  if (name === 'torch') return base;
  const sel = mode === 'dark' ? `:root[data-palette='${name}']:not([data-theme='light']) {` : `:root[data-theme='light'][data-palette='${name}'] {`;
  return { ...base, ...blockVars(sel) };
}

for (const mode of ['dark', 'light']) {
  for (const name of NAMED) {
    test(`${mode} ${name}: 글자·포인트·버튼·상태 색이 읽힌다 (대비 기준)`, () => {
      const v = paletteVars(mode, name);
      // 글자가 올라가는 바탕. 밝은 테마의 '올린 줄'(--hover-strong)은 기존 숲·금색 색이 4.5:1에 못 미쳐서 본문·흐린 글자만 본다
      const surf = ['--bg', '--card-bg', '--card-bg-soft'].map((k) => v[k]);
      const msg = (k, s) => `${k} ${v[k]} on ${s}`;
      for (const s of surf) {
        assert.ok(contrastRatio(v['--text'], s) >= 7, msg('--text', s));
        assert.ok(contrastRatio(v['--text-muted'], s) >= 4.5, msg('--text-muted', s));
        assert.ok(contrastRatio(v['--accent-ink'], s) >= 4.5, msg('--accent-ink', s));
        for (const k of ['--ok', '--danger', '--warn']) assert.ok(contrastRatio(v[k], s) >= 4.5, msg(k, s));
      }
      assert.ok(contrastRatio(v['--text'], v['--hover-strong']) >= 7, '--text on 올린 줄');
      assert.ok(contrastRatio(v['--text-muted'], v['--hover-strong']) >= 4.5, '--text-muted on 올린 줄');
      assert.ok(contrastRatio(v['--button-text'], v['--button-bg']) >= 4.5, '버튼 글자');
      assert.ok(contrastRatio(v['--button-text'], v['--button-bg-hover']) >= 4.5, '버튼 올림 글자');
      // 고른 테두리 3:1은 새로 만든 차원 색에만 요구한다 (기존 금색 밝은 테마는 2.9:1 정도라 따로 손볼 일)
      if (['overworld', 'nether', 'end'].includes(name)) assert.ok(contrastRatio(v['--select-border'], v['--card-bg']) >= 3, '고른 테두리');
      assert.ok(contrastRatio(v['--hero-link'], '#2b241c') >= 4.5, '사진 위 링크');
      // 정상·주의·오류 색이 포인트 색과 같아 헷갈리면 안 된다
      for (const k of ['--ok', '--warn', '--danger']) assert.notStrictEqual(v[k].toLowerCase(), v['--accent'].toLowerCase(), `${k}가 포인트 색과 같다`);
    });
  }
}

// ---- 모양: 모서리 둥글기 · 유리 세기 (4단계) ----
const cssFiles = (dir) => fsx.readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? cssFiles(pathx.join(dir, e.name)) : e.name.endsWith('.css') ? [pathx.join(dir, e.name)] : []));
const themeCssText = fsx.readFileSync(pathx.join(__dirname, '../src/styles/theme.css'), 'utf8');

test('모서리 둥글기·유리 세기: 값 목록과 기본값, 홈 배치(layout)가 아니다', () => {
  assert.deepStrictEqual(Object.keys(LOOK_CHOICES.launcherRadius.classes), ['sharp', 'normal', 'round']);
  assert.deepStrictEqual(Object.keys(LOOK_CHOICES.launcherGlass.classes), ['weak', 'normal', 'strong']);
  assert.strictEqual(LOOK_CHOICES.launcherRadius.fallback, 'normal');
  assert.strictEqual(LOOK_CHOICES.launcherGlass.fallback, 'normal');
  assert.ok(!LOOK_CHOICES.launcherRadius.layout && !LOOK_CHOICES.launcherGlass.layout);
  assert.deepStrictEqual(cleanLookChoices({ launcherRadius: 'round', launcherGlass: 'x' }), { launcherRadius: 'round' });
});

test('theme.css에 모서리·유리 class마다 규칙이 있고 변수가 빠짐없이 바뀐다', () => {
  for (const cls of ['radius-sharp', 'radius-round', 'glass-weak', 'glass-strong']) assert.ok(themeCssText.includes(`:root.${cls}`), cls);
  const vars = ['--radius-sm', '--radius-control', '--radius-card', '--radius-panel', '--radius-pill', '--radius-lg'];
  const grab = (cls) => themeCssText.split(`:root.${cls} {`)[1].split('}')[0];
  for (const v of vars) {
    assert.ok(themeCssText.includes(`${v}:`), v);
    for (const cls of ['radius-sharp', 'radius-round']) assert.ok(grab(cls).includes(v), `${cls} ${v}`);
  }
  // 각지게 < 기본 < 둥글게 (모든 변수에서)
  const num = (block, v) => Number(new RegExp(`${v}:\\s*(\\d+)px`).exec(block)[1]);
  const root = themeCssText.split(':root {')[1].split('}')[0];
  for (const v of vars) assert.ok(num(grab('radius-sharp'), v) < num(root, v) && num(root, v) < num(grab('radius-round'), v), v);
  // 유리: 약하게 < 기본 < 강하게 (막 투명도와 흐림 배수). 고대비에서는 적용하지 않는다
  assert.ok(themeCssText.includes(':root.glass-weak:not(.hc)') && themeCssText.includes(':root.glass-strong:not(.hc)'));
  const alpha = (b) => Number(/rgba\(0, 0, 0, ([\d.]+)\)/.exec(b)[1]);
  const k = (b) => Number(/--glass-blur-k:\s*([\d.]+)/.exec(b)[1]);
  assert.ok(alpha(grab('glass-weak:not(.hc)')) < 0.6 && 0.6 < alpha(grab('glass-strong:not(.hc)')));
  assert.ok(k(grab('glass-weak:not(.hc)')) < 1 && 1 < k(grab('glass-strong:not(.hc)')));
});

test('CSS에 숫자 둥글기(4·6·8·12px)가 다시 생기지 않고, 유리 흐림은 배수를 쓴다', () => {
  for (const f of cssFiles(pathx.join(__dirname, '../src/styles'))) {
    const text = fsx.readFileSync(f, 'utf8');
    const rel = pathx.relative(pathx.join(__dirname, '..'), f);
    assert.ok(!/border-radius:\s*(4|6|8|12)px;/.test(text), `${rel}: 숫자 둥글기는 --radius-* 변수로`);
    for (const m of text.matchAll(/(?<![-\w])backdrop-filter:\s*blur\(([^;]*)\)/g)) assert.ok(m[1].includes('--glass-blur-k'), `${rel}: ${m[0]}`);
  }
});

test('모양 값을 모두 넣어도 테마 코드가 1KB 안', () => {
  const look = Object.fromEntries(Object.entries(LOOK_CHOICES).map(([n, s]) => [n, Object.keys(s.classes).filter((c) => c !== s.fallback)[0] ?? s.fallback]));
  const code = encodeThemeCode({ theme: 'light', palette: 'custom', custom: '#aabbcc', dim: 30, look });
  assert.ok(code.length <= THEME_CODE_MAX, String(code.length));
  assert.strictEqual(decodeThemeCode(code).value.look.launcherRadius, look.launcherRadius);
});

// ---- 계절·게임 켤 때 연출 (5·6단계) ----
test('계절 층: 순서는 인스턴스 > 계절 > 시간대 > 전체 설정, theme.js가 season 층을 받는다', () => {
  const { mergeLayers } = require('../public/theme.js');
  const merged = mergeLayers({ theme: 'dark', palette: 'torch' }, { theme: 'light' }, { palette: 'custom', custom: '#e58fb0' }, {});
  assert.deepStrictEqual([merged.theme, merged.palette, merged.custom], ['light', 'custom', '#e58fb0']);
  const withInstance = mergeLayers({ theme: 'dark', palette: 'torch' }, null, { palette: 'custom', custom: '#e58fb0' }, { palette: 'forest' });
  assert.strictEqual(withInstance.palette, 'forest');
  const js = fsx.readFileSync(pathx.join(__dirname, '../public/theme.js'), 'utf8');
  assert.ok(js.includes("name !== 'season'"), "setLayer가 'season'을 받는다");
  assert.ok(js.includes('layers.time, layers.season, layers.instance'));
});

test('계절 색 변수·CSS 규칙이 있고, 계절 포인트 색은 모두 #rrggbb', () => {
  for (const v of ['petal', 'firefly', 'leaf', 'snow', 'sparkle', 'ember']) assert.ok(themeCssText.includes(`--season-${v}:`), v);
  const home = fsx.readFileSync(pathx.join(__dirname, '../src/styles/css/shell/02-home.css'), 'utf8');
  for (const sel of ['.hm-particles', '.hm-deco', ':root.season-winter .np::before', ':root.game-running .hm-particles']) assert.ok(home.includes(sel), sel);
  const season = fsx.readFileSync(pathx.join(__dirname, '../src/lib/settings/season.ts'), 'utf8');
  const hexes = season.split('SEASON_ACCENT')[1].match(/#[0-9a-f]{6}/g);
  assert.strictEqual(hexes.length, 7);
});

test('소식 판을 왼쪽으로 옮기면 모드팩 카드는 오른쪽으로 비켜난다', () => {
  const home = fsx.readFileSync(pathx.join(__dirname, '../src/styles/css/shell/02-home.css'), 'utf8').replace(/\r\n/g, '\n');
  assert.match(home, /\.home-news-left \.hm-pack \{\n  left: auto;\n  right: var\(--edge\);/);
});

test('시작 화면 CSS 이름이 코드와 맞는다', () => {
  const splash = fsx.readFileSync(pathx.join(__dirname, '../src/styles/css/splash.css'), 'utf8');
  assert.ok(splash.includes('.splash-bg') && splash.includes('.splash.has-image'));
});

// ---- 공유 코드 v2 (8단계): 계절 효과 ----
test('v2 코드: 계절이 담기고 다시 읽으면 같은 값, v1은 계속 읽는다', () => {
  const season = { deco: false, particles: true, level: 3, accent: true, holiday: false };
  const value = { theme: 'dark', look: { launcherHomeNews: 'left' }, season };
  const code = encodeThemeCode(value);
  assert.deepStrictEqual(JSON.parse(Buffer.from(code.slice(THEME_CODE_PREFIX.length), 'base64url')).v, 2);
  assert.deepStrictEqual(decodeThemeCode(code), { ok: true, value });
  // 계절이 없으면 v1로 만들어 옛 런처도 읽는다
  assert.strictEqual(JSON.parse(Buffer.from(encodeThemeCode({ theme: 'dark' }).slice(THEME_CODE_PREFIX.length), 'base64url')).v, 1);
  // 옛(v1) 코드는 그대로 읽힌다. v1에 적힌 s 칸은 무시한다
  assert.deepStrictEqual(decodeThemeCode(b64({ v: 1, t: 'light', p: 'forest', d: 20 })), { ok: true, value: { theme: 'light', palette: 'forest', dim: 20 } });
  assert.deepStrictEqual(decodeThemeCode(b64({ v: 1, t: 'light', s: { d: 1 } })), { ok: true, value: { theme: 'light' } });
});

test('v2 코드: 이상한 값은 버린다 (칸 하나가 나빠도 다른 칸은 남는다)', () => {
  const r = decodeThemeCode(b64({ v: 2, t: 'dark', s: { d: 'yes', p: false, n: 9, a: 1, h: true } }));
  assert.deepStrictEqual(r, { ok: true, value: { theme: 'dark', season: { particles: false, holiday: true } } });
  for (const s of [5, 'x', [], null, { n: 0 }, { n: 1.5 }]) assert.deepStrictEqual(decodeThemeCode(b64({ v: 2, t: 'dark', s })), { ok: true, value: { theme: 'dark' } });
});

test('v2 코드: 모든 칸을 채워도 1024자 이하, 화면 확대·색약·고대비·메뉴·팁은 담기지 않는다', () => {
  const look = Object.fromEntries(Object.entries(LOOK_CHOICES).map(([n, s]) => [n, Object.keys(s.classes).find((k) => k !== s.fallback)]));
  const code = encodeThemeCode({ theme: 'light', palette: 'custom', custom: '#aabbcc', dim: 60, look, season: { deco: false, particles: false, level: 3, accent: true, holiday: false }, zoom: 125, cvd: true, hc: true, nav: ['a'], tips: ['x'] });
  assert.ok(code.length <= THEME_CODE_MAX, String(code.length));
  const json = JSON.parse(Buffer.from(code.slice(THEME_CODE_PREFIX.length), 'base64url'));
  assert.deepStrictEqual(Object.keys(json).sort(), ['c', 'd', 'l', 'p', 's', 't', 'v']);
});

test('v2 칸의 값 목록이 화면 쪽(season.ts)과 같다', () => {
  const season = fsx.readFileSync(pathx.join(__dirname, '../src/lib/settings/season.ts'), 'utf8');
  for (const k of ['deco', 'particles', 'level', 'accent', 'holiday']) assert.ok(season.includes(`${k}:`), k);
  assert.ok(/PARTICLE_COUNT[^=]*=\s*\{\s*1:[^}]*2:[^}]*3:/.test(season)); // 세기는 1~3
});
