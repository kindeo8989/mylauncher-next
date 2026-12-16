// 화면 테마(밝게/어둡게/시스템 따르기)를 적용하고 저장한다.
// index.html의 <head>에서 불러와서, 첫 화면이 그려지기 전에 테마가 적용되게 한다 (색이 번쩍이는 것을 막는다).
const THEMES = ['light', 'dark', 'system'];
const DEFAULT_THEME = 'dark';
const THEME_STORAGE_KEY = 'theme';
// 포인트 색(설정 > 테마): 횃불(주황, 기본) · 숲(초록) · 금색. 색 값은 theme.css의 [data-palette]에 있다.
// 'custom'은 사용자가 색 고르개로 고른 색(localStorage paletteCustom), 'fromBg'는 홈 배경에서 뽑은 색.
// 이 목록은 Rust instance.rs LOOK_PALETTES, pages/instances/types.ts LookPalette, pages/settings/LookPanel.tsx PALETTES와 같아야 한다 (시험이 확인한다).
// 'fromSkin'은 내 스킨(몸·팔)에서 뽑은 색. 오버월드(하늘 파랑)·네더(용암 주황)·엔드(연노랑)는 마인크래프트 차원을 닮은 이름 있는 색이다.
const PALETTES = ['torch', 'forest', 'gold', 'overworld', 'nether', 'end', 'custom', 'fromBg', 'fromSkin'];
const DEFAULT_PALETTE = 'torch';
const PALETTE_STORAGE_KEY = 'palette';
const CUSTOM_STORAGE_KEY = 'paletteCustom';
const RECENT_STORAGE_KEY = 'paletteRecent';
const RECENT_MAX = 5;
const BG_ACCENT_STORAGE_KEY = 'paletteBgAccent'; // 지금 홈 배경에서 뽑은 색 (첫 화면부터 쓰려고 저장해 둔다)
const SKIN_ACCENT_STORAGE_KEY = 'paletteSkinAccent'; // 지금 내 스킨에서 뽑은 색 (같은 이유로 저장해 둔다)
// 보기 편하게 (설정 > 화면): 화면 확대(%) · 색약 모드 · 고대비 모드. 인스턴스·시간대 덮어쓰기와 상관없이 늘 적용한다.
// ZOOMS는 Rust game/config/settings_cmd.rs의 ZOOM_PERCENTS와 같아야 한다.
const ZOOMS = [90, 100, 110, 125];
const DEFAULT_ZOOM = 100;
const ZOOM_STORAGE_KEY = 'uiZoom';
const CVD_STORAGE_KEY = 'colorBlind'; // 'on' | 'off' → <html class="cvd">
const HC_STORAGE_KEY = 'highContrast'; // 'on' | 'off' → <html class="hc">
// 미리 만든 포인트 색의 기준색 (고대비일 때 글자용 색을 7:1로 다시 계산하는 데 쓴다. 색 값은 theme.css와 같다)
const PALETTE_BASE = { torch: '#e08a3c', forest: '#6fbf5a', gold: '#d9a94e', overworld: '#5aaef0', nether: '#f0702f', end: '#e6da8f' };

// 저장된 값이 이상하면 기본값으로 돌린다. (정해진 세 가지만 믿는다)
function normalizeTheme(value) {
  return THEMES.includes(value) ? value : DEFAULT_THEME;
}

// 저장된 포인트 색이 이상하면 기본값(횃불)으로 돌린다.
function normalizePalette(value) {
  return PALETTES.includes(value) ? value : DEFAULT_PALETTE;
}

// 화면 확대: 90·100·110·125만 믿고, 나머지(문자열·소수·범위 밖)는 100
function normalizeZoom(value) {
  const n = typeof value === 'number' ? value : typeof value === 'string' && /^\d{2,3}$/.test(value) ? Number(value) : NaN;
  return ZOOMS.includes(n) ? n : DEFAULT_ZOOM;
}

// 켜기/끄기 저장값: 'on'만 켜짐, 나머지는 꺼짐
function normalizeFlag(value) {
  return value === 'on' ? 'on' : 'off';
}

// 색이 '#rrggbb' 모양이면 소문자로 돌려주고, 아니면 null (바깥에서 온 값은 이 모양만 믿는다).
function normalizeHex(value) {
  return typeof value === 'string' && /^#[0-9a-fA-F]{6}$/.test(value) ? value.toLowerCase() : null;
}

// ---- 색 계산 (자유 포인트 색) ----
// 사용자가 고른 색 하나에서 포인트 색 묶음을 만든다. 어떤 색을 골라도 글자가 읽히게 밝기를 자동으로 고친다.
// 본문 글자 4.5:1, 테두리·아이콘 3:1. 색의 값은 theme.css에 있고, 여기 SURFACES는 대비를 재는 데만 쓴다
// (theme.css의 바탕 값과 같아야 한다 — tests/theme.test.cjs가 맞는지 확인한다).
const TINT = 0.06; // 바탕에 포인트 색을 섞는 비율 (theme.css의 color-mix 6%와 같아야 한다)
const SURFACES = {
  // text: 글자가 올라가는 가장 불리한 바탕, main: 카드(테두리·아이콘 기준)
  dark: { text: '#2c2620', main: '#1b1814', page: '#12100d' },
  light: { text: '#d8d4ca', main: '#f3f0e9', page: '#d8d4ca' },
};
const HERO_BASE = '#2b241c'; // 사진 위 링크 글자 기준(사진 위 어두운 막)

function hexToRgb(hex) {
  return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
}
function rgbToHex(rgb) {
  return '#' + rgb.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join('');
}
function mixHex(a, b, amount) {
  const ra = hexToRgb(a);
  const rb = hexToRgb(b);
  return rgbToHex(ra.map((v, i) => v * amount + rb[i] * (1 - amount)));
}
function luminance(hex) {
  const [r, g, b] = hexToRgb(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
// 두 색의 대비(1~21, WCAG)
function contrastRatio(a, b) {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}
function hexToHsl(hex) {
  const [r, g, b] = hexToRgb(hex).map((v) => v / 255);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return [0, 0, l];
  const s = d / (1 - Math.abs(2 * l - 1));
  let h;
  if (max === r) h = ((g - b) / d) % 6;
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return [(h * 60 + 360) % 360, s, l];
}
function hslToHex(h, s, l) {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  const sector = Math.floor((((h % 360) + 360) % 360) / 60);
  const rgb = [[c, x, 0], [x, c, 0], [0, c, x], [0, x, c], [x, 0, c], [c, 0, x]][sector];
  return rgbToHex(rgb.map((v) => (v + m) * 255));
}
function shiftLightness(hex, delta) {
  const [h, s, l] = hexToHsl(hex);
  return hslToHex(h, s, Math.max(0, Math.min(1, l + delta)));
}
// 색(color)이 바탕(against) 위에서 최소 대비(min)를 넘을 때까지 밝기만 조금씩 옮긴다 (색상·채도는 그대로).
// direction: 'lighter'(더 밝게) · 'darker'(더 어둡게). 비우면 바탕보다 밝은 색은 더 밝게, 어두운 색은 더 어둡게. 이미 넘으면 그대로 돌려준다.
function fixContrast(color, against, min, direction) {
  if (contrastRatio(color, against) >= min) return color;
  const [h, s, l0] = hexToHsl(color);
  const up = direction ? direction === 'lighter' : luminance(color) >= luminance(against);
  const step = up ? 0.01 : -0.01;
  let l = l0;
  let out = color;
  for (let i = 0; i < 100; i += 1) {
    l = Math.max(0, Math.min(1, l + step));
    out = hslToHex(h, s, l);
    if (contrastRatio(out, against) >= min || l === 0 || l === 1) break;
  }
  return out;
}

// 포인트 색이 "정상(초록)"·"주의(노랑)" 색과 헷갈리는 계열인지. CSS가 data-accent-near에 맞춰 --ok/--warn을 돌린다.
function accentNear(hex) {
  const [h, s] = hexToHsl(hex);
  if (s < 0.25) return '';
  if (h >= 75 && h < 150) return 'green';
  if (h >= 38 && h < 75) return 'gold';
  return '';
}

// 고른 색(hex)과 화면 밝기(mode: 'dark'|'light')로 포인트 색 묶음을 만든다. 돌려주는 값:
//   vars  : <html>에 넣을 변수 이름 → 값
//   accent: 실제로 쓰는 포인트 색 (읽기 보장으로 고쳐졌을 수 있다)
//   fixed : 고른 색과 달라졌으면 true ("읽기 쉽게 조금 고쳤어요")
// strict(고대비 모드): 본문 글자 7:1, 테두리·아이콘 4.5:1로 기준을 올린다.
function deriveAccent(hex, mode, strict) {
  const textMin = strict ? 7 : 4.5;
  const iconMin = strict ? 4.5 : 3;
  const picked = normalizeHex(hex) || '#e08a3c';
  const dark = mode !== 'light';
  const surf = dark ? SURFACES.dark : SURFACES.light;
  const textSurface = mixHex(picked, surf.text, TINT);
  const mainSurface = mixHex(picked, surf.main, TINT);
  const [hue, sat] = hexToHsl(picked);

  const inkDark = hslToHex(hue, Math.min(0.5, sat), 0.08); // 밝은 포인트 위 글자: 같은 색상의 아주 어두운 색
  const inkLight = '#ffffff';
  let onAccent = inkDark;
  if (!dark && contrastRatio(picked, inkLight) > contrastRatio(picked, inkDark)) onAccent = inkLight;

  let accent = picked;
  const inkIsDark = onAccent === inkDark; // 버튼 글자가 어두우면 포인트를 밝게, 흰색이면 어둡게
  if (dark) accent = fixContrast(accent, textSurface, iconMin, 'lighter'); // 짙은 바탕에서 아이콘·테두리로도 보이게
  accent = fixContrast(accent, onAccent, textMin, inkIsDark ? 'lighter' : 'darker'); // 버튼 위 글자
  const accentInk = fixContrast(accent, textSurface, textMin, dark ? 'lighter' : 'darker');
  const selectBorder = dark ? (strict ? fixContrast(accent, mainSurface, iconMin, 'lighter') : accent) : fixContrast(accent, mainSurface, iconMin, 'darker');
  // 올렸을 때 색: 버튼 글자 반대쪽으로 조금 이동(어두운 글자면 더 밝게). 글자 대비는 다시 맞춘다.
  const away = luminance(onAccent) < luminance(accent) ? 0.07 : -0.07;
  const hover = fixContrast(shiftLightness(accent, away), onAccent, textMin, inkIsDark ? 'lighter' : 'darker');
  // 사진 위 링크 글자는 어느 테마에서나 밝게
  const heroLink = fixContrast(shiftLightness(accent, 0.1), HERO_BASE, textMin, 'lighter');
  // 형광펜: 어두운 테마에서는 너무 밝은 색을 낮춰서 글자가 묻히지 않게 한다
  const hl = dark ? hslToHex(hue, sat, Math.min(hexToHsl(accent)[2], 0.55)) : accent;
  const rgba = (c, a) => `rgba(${hexToRgb(c).join(', ')}, ${a})`;

  const vars = {
    '--custom-accent': picked,
    '--accent': accent,
    '--accent-ink': accentInk,
    '--accent-hover': hover,
    '--accent-soft': rgba(accent, dark ? 0.14 : 0.16),
    '--on-accent': onAccent,
    '--highlight-bg': rgba(hl, dark ? 0.32 : 0.34),
    '--button-bg': accent,
    '--button-bg-hover': hover,
    '--button-text': onAccent,
    '--play-hover-bg': hover,
    '--select-border': selectBorder,
    '--select-bg': rgba(accent, dark ? 0.12 : 0.16),
    '--hero-link': heroLink,
  };
  return { vars, accent, fixed: accent !== picked, near: accentNear(picked) };
}

// 겹쳐 쓰는 설정(전체 < 시간대 < 인스턴스): 뒤에 있는 층에 값이 있으면 그 값을 쓴다. 비어 있는 칸은 건너뛴다.
function mergeLayers(...layers) {
  const out = {};
  for (const layer of layers) {
    if (!layer || typeof layer !== 'object') continue;
    for (const key of ['theme', 'palette', 'custom']) {
      if (layer[key] !== undefined && layer[key] !== null && layer[key] !== '') out[key] = layer[key];
    }
  }
  return out;
}

// 선택값을 실제 화면에 쓸 색 이름('light' 또는 'dark')으로 바꾼다.
function resolveTheme(choice, systemPrefersDark) {
  const normalized = normalizeTheme(choice);
  if (normalized === 'system') return systemPrefersDark ? 'dark' : 'light';
  return normalized;
}

// ---- 홈 화면 모양·배치 (설정 > 테마) ----
// 고른 값에 따라 <html>에 표시(class)를 붙이면 CSS(home.css·shell/02-home.css)가 그 모양·자리로 바꾼다.
// 앱을 켤 때 첫 화면부터 적용되게 아래에서 바로 처리한다. 저장소를 못 읽거나 이상한 값이면 기본값을 쓴다.
//   모양 — 제목 줄: flat(글래스 줄, 기본) · clear(배경 없음) / 사이드바: flat · round · clear / 아래 바: full · panel · clear /
//          서버 알약: glass · clear / 소식 카드: glass · clear
//   배치 — 소식 판: right(오른쪽 위, 기본) · left · off(숨김) / 서버 알약: show · off / 인스턴스 선반: show · off /
//          플레이 자리: right(기본) · left / 관리 버튼: show · off. (플레이 버튼 자체는 숨길 수 없다)
//   모서리 둥글기 launcherRadius: sharp · normal(기본) · round / 유리 세기 launcherGlass: weak · normal(기본) · strong (theme.css가 변수를 바꾼다. 홈 배치가 아니라서 layout 표시는 없다)
const LOOK_CHOICES = {
  launcherTitleBar: { key: 'titleBarStyle', fallback: 'flat', classes: { flat: [], clear: ['titlebar-clear'] } },
  launcherSidebar: { key: 'sidebarStyle', fallback: 'flat', classes: { flat: [], round: ['sidebar-round'], clear: ['sidebar-clear'] } },
  launcherPlayBar: { key: 'playBarStyle', fallback: 'full', classes: { full: ['playbar-full'], panel: [], clear: ['playbar-full', 'playbar-clear'] } },
  launcherPills: { key: 'pillsStyle', fallback: 'glass', classes: { glass: [], clear: ['pills-clear'] } },
  launcherNews: { key: 'newsStyle', fallback: 'glass', classes: { glass: [], clear: ['news-clear'] } },
  launcherHomeNews: { key: 'homeNews', fallback: 'right', layout: true, classes: { right: [], left: ['home-news-left'], off: ['home-news-off'] } },
  launcherHomePills: { key: 'homePills', fallback: 'show', layout: true, classes: { show: [], off: ['home-pills-off'] } },
  launcherHomeShelf: { key: 'homeShelf', fallback: 'show', layout: true, classes: { show: [], off: ['home-shelf-off'] } },
  launcherHomePlay: { key: 'homePlay', fallback: 'right', layout: true, classes: { right: [], left: ['home-play-left'] } },
  launcherHomeManage: { key: 'homeManage', fallback: 'show', layout: true, classes: { show: [], off: ['home-manage-off'] } },
  launcherRadius: { key: 'radiusStyle', fallback: 'normal', classes: { sharp: ['radius-sharp'], normal: [], round: ['radius-round'] } },
  launcherGlass: { key: 'glassStyle', fallback: 'normal', classes: { weak: ['glass-weak'], normal: [], strong: ['glass-strong'] } },
};

// 이름 → 정해진 값만 남긴 모양 설정 (공유 코드 등 바깥에서 온 값 검사용). 모르는 이름·값은 버린다.
function cleanLookChoices(raw) {
  const out = {};
  if (!raw || typeof raw !== 'object') return out;
  for (const [name, spec] of Object.entries(LOOK_CHOICES)) {
    const v = raw[name];
    if (typeof v === 'string' && Object.prototype.hasOwnProperty.call(spec.classes, v)) out[name] = v;
  }
  return out;
}

// ---- 테마 공유 코드 (설정 > 테마 > 테마 공유) ----
// 테마(밝게·어둡게), 포인트 색(이름 또는 #rrggbb), 홈 모양·배치, 배경 어둡게를 짧은 글로 주고받는다.
// 배경 파일·배경 id·경로는 넣지 않는다 (이 PC에만 있는 것). 모양: "MLTHEME1-" + base64url(JSON), 전체 1KB까지.
// 받은 글은 믿지 않는다: 모든 칸을 정해진 목록·모양으로 검사하고, 모르는 칸은 버리고, 하나라도 못 읽으면 아무것도 바꾸지 않는다.
const THEME_CODE_PREFIX = 'MLTHEME1-';
const THEME_CODE_MAX = 1024;
const THEME_CODE_DIM_MAX = 60; // 배경 어둡게 최대 % (Rust game/config/settings.rs의 MAX_BG_DIM과 같다)

// v2에서 더해진 칸: 계절 효과 { deco, particles, level 1~3, accent, holiday }(칸마다 선택).
// 값의 목록은 src/lib/settings/season.ts와 같다 (시험이 본다). 보기 편하게(화면 확대·색약·고대비)·메뉴는 담지 않는다
const SEASON_FLAGS = ['deco', 'particles', 'accent', 'holiday'];
function cleanSeasonCode(raw) {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const out = {};
  for (const k of SEASON_FLAGS) if (typeof raw[k] === 'boolean') out[k] = raw[k];
  if (Number.isInteger(raw.level) && raw.level >= 1 && raw.level <= 3) out.level = raw.level;
  return Object.keys(out).length ? out : null;
}

// 값 묶음 → 정해진 값만 남긴 묶음 { theme?, palette?, custom?, dim?, look?, season? }
function cleanThemeCode(raw) {
  const out = {};
  if (!raw || typeof raw !== 'object') return out;
  if (THEMES.includes(raw.theme)) out.theme = raw.theme;
  const custom = normalizeHex(raw.custom);
  if (PALETTES.includes(raw.palette) && (raw.palette !== 'custom' || custom)) out.palette = raw.palette;
  if (out.palette === 'custom') out.custom = custom;
  if (Number.isInteger(raw.dim) && raw.dim >= 0 && raw.dim <= THEME_CODE_DIM_MAX) out.dim = raw.dim;
  const look = cleanLookChoices(raw.look);
  if (Object.keys(look).length) out.look = look;
  const season = cleanSeasonCode(raw.season);
  if (season) out.season = season;
  return out;
}

function encodeThemeCode(raw) {
  const clean = cleanThemeCode(raw);
  // 계절이 없으면 v1 그대로 (옛 런처도 읽는다). 있으면 v2
  const sv = clean.season && { d: clean.season.deco, p: clean.season.particles, n: clean.season.level, a: clean.season.accent, h: clean.season.holiday };
  const json = JSON.stringify({ v: clean.season ? 2 : 1, t: clean.theme, p: clean.palette, c: clean.custom, d: clean.dim, l: clean.look, s: sv });
  const b64 = btoa(json).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  return THEME_CODE_PREFIX + b64;
}

// 글 → { ok: true, value } 또는 { ok: false, error }. 못 읽으면 어떤 값도 돌려주지 않는다.
function decodeThemeCode(text) {
  const bad = (error) => ({ ok: false, error });
  if (typeof text !== 'string') return bad('코드가 아니에요.');
  const code = text.trim();
  if (code.length > THEME_CODE_MAX) return bad('코드가 너무 길어요.');
  if (!code.startsWith(THEME_CODE_PREFIX)) return bad('MyLauncher 테마 코드가 아니에요.');
  const body = code.slice(THEME_CODE_PREFIX.length);
  if (!/^[A-Za-z0-9_-]+$/.test(body)) return bad('코드가 깨졌어요.');
  let data;
  try {
    const b64 = body.replace(/-/g, '+').replace(/_/g, '/');
    data = JSON.parse(atob(b64 + '='.repeat((4 - (b64.length % 4)) % 4)));
  } catch {
    return bad('코드가 깨졌어요.');
  }
  if (!data || typeof data !== 'object' || Array.isArray(data) || (data.v !== 1 && data.v !== 2)) return bad('이 런처에서 쓸 수 없는 코드예요.');
  const s = data.v === 2 && data.s && typeof data.s === 'object' ? { deco: data.s.d, particles: data.s.p, level: data.s.n, accent: data.s.a, holiday: data.s.h } : undefined;
  const value = cleanThemeCode({ theme: data.t, palette: data.p, custom: data.c, dim: data.d, look: data.l, season: s });
  if (!Object.keys(value).length) return bad('적용할 값이 없어요.');
  return { ok: true, value };
}

// 시험(node --test)에서 불러올 수 있게 내보낸다. 화면에서는 module이 없어서 건너뛴다.
if (typeof module !== 'undefined') {
  module.exports = {
    THEMES, DEFAULT_THEME, normalizeTheme, resolveTheme, PALETTES, DEFAULT_PALETTE, normalizePalette,
    normalizeHex, contrastRatio, fixContrast, deriveAccent, mixHex, mergeLayers, SURFACES, TINT, LOOK_CHOICES, cleanLookChoices,
    cleanThemeCode, encodeThemeCode, decodeThemeCode, THEME_CODE_PREFIX, THEME_CODE_MAX,
    ZOOMS, DEFAULT_ZOOM, normalizeZoom, normalizeFlag,
  };
}

if (typeof document !== 'undefined') {
  (() => {
    const systemQuery = window.matchMedia('(prefers-color-scheme: dark)');
    let choice = DEFAULT_THEME;
    try {
      choice = normalizeTheme(localStorage.getItem(THEME_STORAGE_KEY));
    } catch {
      // 저장소를 못 읽어도 앱은 기본 테마로 계속 켜진다.
    }
    let palette = DEFAULT_PALETTE;
    try {
      palette = normalizePalette(localStorage.getItem(PALETTE_STORAGE_KEY));
    } catch {
      // 저장소를 못 읽으면 기본 포인트 색으로 켜진다.
    }
    let customHex = null; // 사용자가 직접 고른 색 (#rrggbb)
    try {
      customHex = normalizeHex(localStorage.getItem(CUSTOM_STORAGE_KEY));
    } catch {
      // 못 읽으면 고른 색이 없는 것으로 시작한다.
    }
    let recent = [];
    try {
      const parsed = JSON.parse(localStorage.getItem(RECENT_STORAGE_KEY) || '[]');
      if (Array.isArray(parsed)) recent = parsed.map(normalizeHex).filter(Boolean).slice(0, RECENT_MAX);
    } catch {
      // 최근 색을 못 읽으면 빈 목록으로 시작한다.
    }
    let bgAccent = null; // 홈 배경에서 뽑은 색 (화면 쪽이 setBgAccent로 넣는다)
    try {
      bgAccent = normalizeHex(localStorage.getItem(BG_ACCENT_STORAGE_KEY));
    } catch {
      // 못 읽으면 뽑은 색이 없는 것으로 시작한다.
    }
    let zoom = DEFAULT_ZOOM; // 화면 확대(%)
    let cvd = false; // 색약 모드
    let hc = false; // 고대비 모드
    try {
      zoom = normalizeZoom(localStorage.getItem(ZOOM_STORAGE_KEY));
      cvd = normalizeFlag(localStorage.getItem(CVD_STORAGE_KEY)) === 'on';
      hc = normalizeFlag(localStorage.getItem(HC_STORAGE_KEY)) === 'on';
    } catch {
      // 못 읽으면 보통 화면(100%, 둘 다 꺼짐)으로 켜진다.
    }
    let skinAccent = null; // 내 스킨에서 뽑은 색 (화면 쪽이 setSkinAccent로 넣는다)
    try {
      skinAccent = normalizeHex(localStorage.getItem(SKIN_ACCENT_STORAGE_KEY));
    } catch {
      // 못 읽으면 뽑은 색이 없는 것으로 시작한다.
    }
    const layers = { time: null, season: null, instance: null }; // 시간대·계절·인스턴스가 잠깐 덮어쓰는 값 (저장하지 않는다)
    let info = { requested: null, used: null, fixed: false, palette: DEFAULT_PALETTE };
    let appliedVars = [];
    const listeners = new Set();

    // 전체 설정 위에 시간대, 그 위에 계절 포인트 색, 그 위에 인스턴스 설정을 겹친 지금 실제 값
    const effective = () => mergeLayers({ theme: choice, palette, custom: customHex }, layers.time, layers.season, layers.instance);

    const apply = () => {
      const root = document.documentElement;
      const eff = effective();
      const resolved = resolveTheme(eff.theme, systemQuery.matches);
      root.dataset.theme = resolved;
      root.classList.toggle('cvd', cvd);
      root.classList.toggle('hc', hc);

      let name = normalizePalette(eff.palette);
      let hex = null;
      if (name === 'custom') hex = normalizeHex(eff.custom);
      else if (name === 'fromBg') hex = bgAccent;
      else if (name === 'fromSkin') hex = skinAccent;
      if (!hex && (name === 'custom' || name === 'fromBg' || name === 'fromSkin')) name = DEFAULT_PALETTE; // 색이 없으면 기본 색

      appliedVars.forEach((v) => root.style.removeProperty(v));
      appliedVars = [];
      if (hex) {
        const result = deriveAccent(hex, resolved, hc);
        Object.entries(result.vars).forEach(([key, value]) => {
          root.style.setProperty(key, value);
          appliedVars.push(key);
        });
        root.dataset.palette = 'custom';
        if (result.near) root.dataset.accentNear = result.near;
        else delete root.dataset.accentNear;
        info = { requested: hex, used: result.accent, fixed: result.fixed, palette: eff.palette };
      } else {
        root.dataset.palette = name;
        delete root.dataset.accentNear;
        info = { requested: null, used: null, fixed: false, palette: name };
        // 고대비: 미리 만든 포인트 색도 글자·고른 테두리를 더 진하게(본문 7:1) 다시 계산해 덮는다
        if (hc && PALETTE_BASE[name]) {
          const strictVars = deriveAccent(PALETTE_BASE[name], resolved, true).vars;
          ['--accent-ink', '--select-border'].forEach((key) => {
            root.style.setProperty(key, strictVars[key]);
            appliedVars.push(key);
          });
        }
      }
      // 설정 화면 견본 색
      root.style.setProperty('--swatch-custom', customHex || '');
      if (!customHex) root.style.removeProperty('--swatch-custom');
      if (bgAccent) root.style.setProperty('--swatch-fromBg', bgAccent);
      else root.style.removeProperty('--swatch-fromBg');
      if (skinAccent) root.style.setProperty('--swatch-fromSkin', skinAccent);
      else root.style.removeProperty('--swatch-fromSkin');
      listeners.forEach((fn) => fn());
    };
    // 윈도우 대화 상자 같은 나머지 기본 부품도 선택한 테마를 따르도록 메인 프로세스에 알린다.
    const syncTitleBar = () => {
      if (window.launcher && window.launcher.setTheme) window.launcher.setTheme(effective().theme);
    };
    const save = (key, value) => {
      try {
        localStorage.setItem(key, value);
      } catch {
        // 저장에 실패해도 지금 화면에는 적용한다.
      }
    };
    apply();
    syncTitleBar();
    // "시스템 따르기"일 때 윈도우 설정이 바뀌면 바로 따라간다.
    systemQuery.addEventListener('change', apply);

    window.launcherTheme = {
      get: () => choice,
      set(next) {
        choice = normalizeTheme(next);
        save(THEME_STORAGE_KEY, choice);
        apply();
        syncTitleBar();
      },
    };

    window.launcherPalette = {
      get: () => palette,
      set(next) {
        palette = normalizePalette(next);
        save(PALETTE_STORAGE_KEY, palette);
        apply();
      },
      // 직접 고른 색. 고르면 포인트 색을 'custom'으로 바꾼다. remember=true면 최근 색에 넣는다 (색 고르개를 닫을 때).
      getCustom: () => customHex,
      setCustom(hex, remember) {
        const next = normalizeHex(hex);
        if (!next) return;
        customHex = next;
        palette = 'custom';
        save(CUSTOM_STORAGE_KEY, customHex);
        save(PALETTE_STORAGE_KEY, palette);
        if (remember) {
          recent = [next, ...recent.filter((c) => c !== next)].slice(0, RECENT_MAX);
          save(RECENT_STORAGE_KEY, JSON.stringify(recent));
        }
        apply();
      },
      getRecent: () => recent.slice(),
      // 지금 실제로 쓰는 포인트 색 정보: 고른 색(requested)과 읽기 보장으로 고친 색(used)
      getInfo: () => ({ ...info }),
      // 홈 배경에서 뽑은 색 (null이면 없음). 다음에 켤 때 첫 화면부터 쓰도록 저장해 둔다.
      setBgAccent(hex) {
        const next = normalizeHex(hex);
        if (next === bgAccent) return;
        bgAccent = next;
        if (next) save(BG_ACCENT_STORAGE_KEY, next);
        else {
          try {
            localStorage.removeItem(BG_ACCENT_STORAGE_KEY);
          } catch {
            // 지우지 못해도 지금 화면에는 적용한다.
          }
        }
        apply();
      },
      // 내 스킨에서 뽑은 색 (null이면 없음: 로그인 안 함·스킨 없음). setBgAccent와 같은 방식
      setSkinAccent(hex) {
        const next = normalizeHex(hex);
        if (next === skinAccent) return;
        skinAccent = next;
        if (next) save(SKIN_ACCENT_STORAGE_KEY, next);
        else {
          try {
            localStorage.removeItem(SKIN_ACCENT_STORAGE_KEY);
          } catch {
            // 지우지 못해도 지금 화면에는 적용한다.
          }
        }
        apply();
      },
      subscribe(fn) {
        listeners.add(fn);
        return () => listeners.delete(fn);
      },
    };

    // 인스턴스·계절·시간대처럼 "지금만" 덮어쓰는 값. name은 'time'·'season'·'instance', value는 { theme?, palette?, custom? } 또는 null(풀기).
    // 저장하지 않으므로 끄면 전체 설정으로 돌아간다.
    window.launcherLook = {
      setLayer(name, value) {
        if (name !== 'time' && name !== 'season' && name !== 'instance') return;
        const next = value && typeof value === 'object' ? {
          theme: THEMES.includes(value.theme) ? value.theme : undefined,
          palette: PALETTES.includes(value.palette) ? value.palette : undefined,
          custom: normalizeHex(value.custom) || undefined,
        } : null;
        layers[name] = next;
        apply();
        syncTitleBar();
      },
      getEffective: () => effective(),
    };

    // 보기 편하게. 화면 확대는 창(WebView) 자체를 키우므로 Rust(zoom_set)에 알린다. 다른 둘은 <html> class로 CSS가 바꾼다.
    const sendZoom = () => {
      if (window.launcher && window.launcher.setZoom) window.launcher.setZoom(zoom);
    };
    window.launcherAccess = {
      get: () => ({ zoom, cvd, hc }),
      // 일부만 넘겨도 된다. 확대의 이상한 값은 100으로, 켜기/끄기는 true일 때만 켠다
      set(next) {
        if (!next || typeof next !== 'object') return;
        if ('zoom' in next) {
          zoom = normalizeZoom(next.zoom);
          save(ZOOM_STORAGE_KEY, String(zoom));
          sendZoom();
        }
        if ('cvd' in next) {
          cvd = next.cvd === true;
          save(CVD_STORAGE_KEY, cvd ? 'on' : 'off');
        }
        if ('hc' in next) {
          hc = next.hc === true;
          save(HC_STORAGE_KEY, hc ? 'on' : 'off');
        }
        apply();
      },
      // 화면이 켜진 뒤(window.launcher가 생긴 뒤) 저장된 확대를 창에 적용한다
      applyZoom: sendZoom,
    };
  })();

  // "움직임 줄이기": 켜면 <html>에 reduce-motion 표시를 붙여 애니메이션을 거의 없앤다 (motion.css, home.css).
  // 테마처럼 여기(<head>)에서 바로 적용해서, 앱을 켤 때 첫 화면부터 움직이지 않게 한다.
  (() => {
    const REDUCE_MOTION_KEY = 'reduceMotion';
    let reduce = false;
    try {
      reduce = localStorage.getItem(REDUCE_MOTION_KEY) === 'on';
    } catch {
      // 저장소를 못 읽으면 꺼진 상태로 켜진다.
    }
    const apply = () => document.documentElement.classList.toggle('reduce-motion', reduce);
    apply();

    window.launcherMotion = {
      getReduced: () => reduce,
      setReduced(next) {
        reduce = Boolean(next);
        try {
          localStorage.setItem(REDUCE_MOTION_KEY, reduce ? 'on' : 'off');
        } catch {
          // 저장에 실패해도 지금 화면에는 적용한다.
        }
        apply();
      },
    };
  })();

  // ---- 홈 화면 모양·배치 설정들 (설정 > 테마). 고른 값은 <html>에 표시(class)로 붙고, CSS가 그 모양·자리로 바꾼다 (정의는 위의 LOOK_CHOICES) ----
  Object.entries(LOOK_CHOICES).forEach(([name, spec]) => {
    const allClasses = [...new Set(Object.values(spec.classes).flat())];
    const normalize = (value) => (Object.prototype.hasOwnProperty.call(spec.classes, value) ? value : spec.fallback);
    let current = spec.fallback;
    try {
      current = normalize(localStorage.getItem(spec.key));
    } catch {
      // 저장소를 못 읽으면 기본 모양으로 켜진다.
    }
    const apply = () => {
      document.documentElement.classList.remove(...allClasses);
      document.documentElement.classList.add(...spec.classes[current]);
    };
    apply();

    window[name] = {
      get: () => current,
      set(next) {
        current = normalize(next);
        try {
          localStorage.setItem(spec.key, current);
        } catch {
          // 저장에 실패해도 지금 화면에는 적용한다.
        }
        apply();
      },
    };
  });

  // 테마 공유 코드 (설정 화면이 쓴다). 지금 값 묶음을 모으고, 받은 묶음을 적용한다. 배경 어둡게(dim)는 설정 파일 값이라 화면 쪽이 따로 저장한다
  window.launcherThemeCode = {
    encode: encodeThemeCode,
    decode: decodeThemeCode,
    // 지금 테마 값 (dim은 부른 쪽이 넣는다)
    current() {
      const palette = window.launcherPalette.get();
      return { theme: window.launcherTheme.get(), palette, custom: palette === 'custom' ? window.launcherPalette.getCustom() : undefined, look: window.launcherLookChoices.getAll() };
    },
    // 검사를 통과한 값만 적용한다 (dim은 제외: 화면이 saveSettings로 따로 한다)
    apply(value) {
      const v = cleanThemeCode(value);
      if (v.theme) window.launcherTheme.set(v.theme);
      if (v.palette === 'custom') window.launcherPalette.setCustom(v.custom, true);
      else if (v.palette) window.launcherPalette.set(v.palette);
      if (v.look) window.launcherLookChoices.setAll(v.look);
    },
  };

  // 모양·배치 전체를 한꺼번에 다루는 창구 (설정 화면의 [기본 배치로], 테마 공유 코드가 쓴다)
  window.launcherLookChoices = {
    getAll: () => Object.fromEntries(Object.keys(LOOK_CHOICES).map((name) => [name, window[name].get()])),
    // 정해진 이름·값만 적용한다 (cleanLookChoices가 나머지를 버린다). 빠진 이름은 그대로 둔다
    setAll(values) {
      Object.entries(cleanLookChoices(values)).forEach(([name, value]) => window[name].set(value));
    },
    // 홈 배치(소식·알약·선반·플레이 자리·관리 버튼)만 기본으로
    resetLayout() {
      Object.entries(LOOK_CHOICES).forEach(([name, spec]) => spec.layout && window[name].set(spec.fallback));
    },
    isLayoutDefault: () => Object.entries(LOOK_CHOICES).every(([name, spec]) => !spec.layout || window[name].get() === spec.fallback),
  };
}
