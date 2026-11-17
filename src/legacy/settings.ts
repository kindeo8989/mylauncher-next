import { $, makeEl } from './common';
import type { Json } from './types';
import { publishSettingsMeta } from '../lib/launcherInfo';
import { closeDialog } from '../lib/ui';
import { play, renderPlay } from './play';

// 화면 테마 타일: 저장된 선택을 표시하고, 고르면 theme.js가 바로 적용·저장한다.
(document.querySelectorAll<HTMLElement>('input[name="theme"]') as NodeListOf<HTMLInputElement>).forEach((radio) => {
  radio.checked = radio.value === window.launcherTheme.get();
  radio.addEventListener('change', () => {
    if (radio.checked) window.launcherTheme.set(radio.value);
  });
});

// 포인트 색 타일(횃불·숲·금색): 테마 타일과 같은 방식이다.
(document.querySelectorAll<HTMLElement>('input[name="palette"]') as NodeListOf<HTMLInputElement>).forEach((radio) => {
  radio.checked = radio.value === window.launcherPalette.get();
  radio.addEventListener('change', () => {
    if (radio.checked) window.launcherPalette.set(radio.value);
  });
});

// 홈 화면 꾸미기 목록들(제목 줄·사이드바·아래 바·서버 알약·소식 카드): 저장된 선택을 표시하고, 고르면 theme.js가 바로 적용·저장한다.
const LOOK_SELECTS = [
  ['set-look-titlebar', 'launcherTitleBar'],
  ['set-look-sidebar', 'launcherSidebar'],
  ['set-look-playbar', 'launcherPlayBar'],
  ['set-look-pills', 'launcherPills'],
  ['set-look-news', 'launcherNews'],
];
// theme.js가 window에 만들어 두는 모양 고르기 창구들 (이름은 LOOK_SELECTS에 있다)
const look = window as unknown as Record<string, { get(): string; set(value: string): void }>;
LOOK_SELECTS.forEach(([id, api]) => {
  $(id).value = look[api].get();
  $(id).addEventListener('change', () => look[api].set($(id).value));
});
// 다섯 가지를 처음 모양으로 되돌린다 (set에 빈 값을 주면 theme.js가 기본값으로 바꿔 준다).
$('look-reset').addEventListener('click', () => {
  // theme.js가 window에 만들어 두는 모양 고르기 창구들 (이름은 LOOK_SELECTS에 있다)
const look = window as unknown as Record<string, { get(): string; set(value: string): void }>;
LOOK_SELECTS.forEach(([id, api]) => {
    look[api].set('');
    $(id).value = look[api].get();
    $(id).dispatchEvent(new Event('dd-sync')); // 바뀐 값을 메뉴 표시에 알린다
  });
});

// 움직임 줄이기 스위치: 저장된 선택을 표시하고, 누르면 theme.js가 바로 적용·저장한다.
$('set-reduce-motion').checked = window.launcherMotion.getReduced();
$('set-reduce-motion').addEventListener('change', () => window.launcherMotion.setReduced($('set-reduce-motion').checked));

// ---- 설정 화면 ----
// 왼쪽 메뉴(게임: 실행/게임 창/메모리·Java, 런처: 모양/업데이트/저장 위치/계정, 정보) 전환.
// 맨 위 계정 미니 카드도 계정 메뉴를 여는 버튼이다. 값을 바꾸면 바로 저장하고, 저장된 값(검사를 거친 값)으로 화면을 다시 채운다.
const settingsTabButtons = document.querySelectorAll<HTMLElement>('.settings-tab, .settings-account-chip');
const settingsPanels = document.querySelectorAll<HTMLElement>('[data-tab-panel]');

export function showSettingsTab(name: string) {
  // 위쪽 인스턴스 안내 줄은 인스턴스마다 따로 정할 수 있는 탭(실행·게임 창·메모리)에서만 보인다 (settings.css)
  const page = (document.querySelector<HTMLElement>('[data-page="settings"]') as HTMLElement | null);
  if (page) page.dataset.tab = name;
  settingsPanels.forEach((panel) => (panel.hidden = panel.dataset.tabPanel !== name));
  settingsTabButtons.forEach((tab) => {
    tab.classList.toggle('active', tab.dataset.tab === name);
    if (tab.classList.contains('settings-tab')) {
      if (tab.dataset.tab === name) tab.setAttribute('aria-current', 'true');
      else tab.removeAttribute('aria-current');
    }
  });
  if (name === 'folders') refreshLibraryUsage(); // 저장 위치 탭을 열 때마다 게임 폴더 용량을 자동으로 보여 준다
}
settingsTabButtons.forEach((tab) => tab.addEventListener('click', () => showSettingsTab(tab.dataset.tab ?? '')));
showSettingsTab('run');

export let settingsMeta: Json = null;
export function setSettingsMeta(value: Json) {
  settingsMeta = value;
  publishSettingsMeta(value); // React 화면(패치노트의 "내 버전" 표시)도 알게 한다
}
// // 설정 화면을 열 때 받아 둔 { totalRam, ramStep, ramFloor, maxRamFloor, ramCeiling, recommendedRam, defaultJvmArgs, info }
export let currentSettings: Json = null; // 마지막으로 저장된(검사를 거친) 설정
let javaInfo: Json = null; // 마지막으로 확인한 Java 정보

// 정보 탭의 칸을 채운다.
export function setInfo(name: string, text: string) {
  document.querySelectorAll<HTMLElement>(`[data-info="${name}"]`).forEach((el) => (el.textContent = text));
}

// 메모리 값(MB)을 "4GB", "1.5GB"처럼 보여 준다.
const gbNumber = (mb: number) => Number((mb / 1024).toFixed(1));
export function formatRam(mb: number) {
  return `${gbNumber(mb)}GB`;
}

// ---- 게임 창 메뉴: 창 크기 칩 ----
const SIZE_PRESETS = ['854x480', '1280x720', '1600x900', '1920x1080'];
let sizeCustomOpen = false; // "직접 입력"을 눌러서 숫자 칸이 열려 있는지

function drawSizeChips(s: Json) {
  const key = `${s.width}x${s.height}`;
  if (!SIZE_PRESETS.includes(key)) sizeCustomOpen = true; // 목록에 없는 크기면 직접 입력으로 보인다
  document.querySelectorAll<HTMLElement>('.size-chip').forEach((chip) => {
    const isCustom = chip.dataset.size === 'custom';
    chip.classList.toggle('active', isCustom ? sizeCustomOpen : !sizeCustomOpen && chip.dataset.size === key);
    chip.setAttribute('aria-pressed', String(chip.classList.contains('active')));
  });
  $('size-custom').hidden = !sizeCustomOpen;
  $('set-width').value = s.width;
  $('set-height').value = s.height;
}

document.querySelectorAll<HTMLElement>('.size-chip').forEach((chip) => {
  chip.addEventListener('click', () => {
    if (chip.dataset.size === 'custom') {
      sizeCustomOpen = true;
      if (currentSettings) drawSizeChips(currentSettings);
      return;
    }
    sizeCustomOpen = false;
    const [width, height] = chip.dataset.size!.split('x').map(Number);
    saveSettings({ width, height });
  });
});

// ---- 메모리·Java 메뉴: 메모리 슬라이더 ----
// 슬라이더는 "최대 메모리" 하나다. 뒤에 깔린 초록 띠가 권장 구간(권장 최소 ~ PC 메모리의 절반)이다.
function ramHalf() {
  return Math.floor(settingsMeta.totalRam / 2 / settingsMeta.ramStep) * settingsMeta.ramStep;
}

function ramPercent(mb: number) {
  const { maxRamFloor, ramCeiling } = settingsMeta;
  return ramCeiling > maxRamFloor ? ((mb - maxRamFloor) / (ramCeiling - maxRamFloor)) * 100 : 0;
}

// 눈금 글자(2, 4, 16 · 절반, 28)를 PC 메모리에 맞춰 만든다. 너무 가까운 눈금은 앞의 것만 남긴다.
function buildRamTicks() {
  const { maxRamFloor, ramCeiling, recommendedRam } = settingsMeta;
  const half = ramHalf();
  const ticks = [
    { mb: maxRamFloor, label: formatRam(maxRamFloor), edge: 'edge-first' },
    { mb: recommendedRam, label: formatRam(recommendedRam) },
    { mb: half, label: `${formatRam(half)} · 절반` },
    { mb: ramCeiling, label: formatRam(ramCeiling), edge: 'edge-last' },
  ].filter((tick) => tick.mb >= maxRamFloor && tick.mb <= ramCeiling);
  const kept = [];
  for (const tick of ticks) {
    const last = kept[kept.length - 1];
    // 양쪽 끝 눈금이 가운데 눈금과 겹치면 가운데 눈금을 뺀다
    if (last && ramPercent(tick.mb) - ramPercent(last.mb) < 5) {
      if (tick.edge === 'edge-last' && !last.edge) kept.pop();
      else continue;
    }
    kept.push(tick);
  }
  $('ram-ticks').replaceChildren(
    ...kept.map((tick) => {
      const el = makeEl('span', tick.edge || '', tick.label);
      el.style.left = `${ramPercent(tick.mb)}%`;
      return el;
    }),
  );
  // 권장 구간 띠와 "권장" 글자의 위치
  const start = Math.max(maxRamFloor, recommendedRam);
  const end = Math.min(ramCeiling, half);
  const slider = $('ram-slider');
  if (end > start) {
    slider.style.setProperty('--band-start', `${ramPercent(start)}%`);
    slider.style.setProperty('--band-width', `${ramPercent(end) - ramPercent(start)}%`);
    slider.style.setProperty('--band-center', `${(ramPercent(start) + ramPercent(end)) / 2}%`);
    $('ram-recommend').hidden = false;
  } else {
    slider.style.setProperty('--band-width', '0%');
    $('ram-recommend').hidden = true;
  }
  $('ram-help').textContent = `모드를 쓸 때는 ${gbNumber(recommendedRam)}GB 이상, PC 메모리의 절반(${gbNumber(half)}GB) 이하가 알맞아요.`;
  $('set-total-ram').textContent = `내 PC 메모리 ${formatRam(settingsMeta.totalRam)}`;
  const range = $('set-max-ram');
  range.min = maxRamFloor;
  range.max = ramCeiling;
  range.step = settingsMeta.ramStep;
}

// 슬라이더를 움직이는 동안(저장 전)에도 큰 숫자와 채움을 바로 바꿔 보여 준다.
function drawRamValue(mb: number) {
  $('set-max-ram-number').textContent = String(gbNumber(mb));
  $('set-max-ram').style.setProperty('--fill', `${ramPercent(mb)}%`);
}

// 최소 메모리 선택 칸: 맨 위는 "자동"(최대와 같게, 기본값), 그 아래는 1GB부터 1GB씩 최대 메모리(그리고 8GB)를 넘지 않는 값까지.
// 직접 고른 값이 목록에 없으면(예: 1.5GB) 같이 넣는다. 최대 메모리를 넘는 값은 목록에 없고, 최대를 낮추면 저장할 때 같이 내려간다.
const MIN_RAM_AUTO = 'auto';
function fillMinRamOptions(maxRam: Json, minRam: Json, auto: Json) {
  const values = new Set(auto ? [] : [minRam]);
  for (let mb = 1024; mb <= Math.min(maxRam, 8192); mb += 1024) values.add(mb);
  const select = $('set-min-ram');
  const autoOption = makeEl('option', '', `자동 (최대와 같게 · ${formatRam(maxRam)})`);
  autoOption.value = MIN_RAM_AUTO;
  select.replaceChildren(
    autoOption,
    ...[...values]
      .sort((a, b) => a - b)
      .map((mb) => {
        const option = makeEl('option', '', formatRam(mb));
        option.value = String(mb);
        return option;
      }),
  );
  select.value = auto ? MIN_RAM_AUTO : String(minRam);
  $('min-ram-help').textContent = auto
    ? '최대 메모리와 같은 양을 처음부터 잡아서 게임이 덜 끊겨요'
    : '게임을 켤 때 처음 잡는 양이에요. 최대 메모리보다 클 수 없어요';
}

// ---- 메모리·Java 메뉴: 고급 설정 ----
function drawAdvancedSummary() {
  if (!currentSettings || !settingsMeta) return;
  const java = !javaInfo
    ? 'Java 확인 중'
    : javaInfo.pending
      ? 'Java 자동'
      : javaInfo.ok
        ? `Java ${javaInfo.major} ${javaInfo.custom ? '직접 고름' : '자동'}`
        : 'Java 못 찾음';
  const jvm = currentSettings.jvmArgs === settingsMeta.defaultJvmArgs ? '기본값' : '직접 바꿈';
  const minRam = currentSettings.minRamAuto ? '자동' : formatRam(currentSettings.minRam);
  // 하나도 바꾸지 않았으면 낯선 말(Java·JVM) 대신 "건드리지 않아도 돼요"라고만 쓴다
  const untouched = currentSettings.minRamAuto && jvm === '기본값' && (!javaInfo || javaInfo.pending || (javaInfo.ok && !javaInfo.custom));
  $('advanced-summary').textContent = untouched ? '모두 기본값이에요 · 보통은 건드리지 않아도 돼요' : `${java} · JVM 옵션 ${jvm} · 최소 메모리 ${minRam}`;
}

// 고급 설정 칸이 펼쳐지고 접힐 때 높이·위아래 여백·투명도를 부드럽게 바꾼다 (모드 화면의 필수 모드 칸과 같은 방식).
// "움직임 줄이기"나 윈도우의 동작 줄이기를 켠 사람에게는 바로 바꾼다. 움직이는 중에 다시 누르면 그 자리에서 반대로 간다.
/** @type {Animation | null} */
let advancedAnimation: Json = null;
async function setAdvancedOpen(open: boolean) {
  const body = $('advanced-body');
  $('advanced-toggle').setAttribute('aria-expanded', String(open));
  if (advancedAnimation) advancedAnimation.cancel();
  advancedAnimation = null;
  const reduce = document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (reduce) {
    body.hidden = !open;
    return;
  }
  const from = body.hidden ? 0 : body.offsetHeight;
  body.hidden = false;
  const style = getComputedStyle(body);
  const full = { height: `${body.scrollHeight}px`, paddingBottom: style.paddingBottom, borderTopWidth: style.borderTopWidth, opacity: 1 };
  const closed = { height: '0px', paddingBottom: '0px', borderTopWidth: '0px', opacity: 0 };
  const start = from === 0 ? closed : { ...full, height: `${from}px` };
  body.style.overflow = 'hidden';
  const animation = body.animate([start, open ? full : closed], { duration: 850, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' });
  advancedAnimation = animation;
  try {
    await animation.finished;
  } catch {
    return; // 다시 눌러서 끊겼다
  }
  advancedAnimation = null;
  body.style.overflow = '';
  body.hidden = !open;
}

$('advanced-toggle').addEventListener('click', () => {
  setAdvancedOpen($('advanced-toggle').getAttribute('aria-expanded') !== 'true');
});

// 지금 게임에 쓰일 Java를 메인 프로세스가 실제로 실행해 보고 알려 준다.
async function refreshJavaInfo() {
  const status = $('java-status');
  try {
    javaInfo = await window.launcher.getJavaInfo();
  } catch {
    javaInfo = { ok: false, error: 'Java를 확인하지 못했어요.', custom: false };
  }
  const bits = javaInfo.is64 ? '64비트' : '32비트';
  let text;
  let kind;
  if (!javaInfo.ok) {
    text = javaInfo.error;
    kind = 'error';
  } else if (javaInfo.pending) {
    // 런처 전용 Java는 처음 게임을 시작할 때 받는다
    text = '런처 전용 Java · 게임 버전에 맞는 것을 처음 시작할 때 받아요';
    kind = 'ok';
  } else if (javaInfo.major < 17) {
    text = `Java ${javaInfo.major} (${bits}) · 17 이상이 필요해요`;
    kind = 'error';
  } else {
    text = `${javaInfo.custom ? '직접 고른' : '런처 전용'} Java ${javaInfo.major} (${bits})`;
    kind = javaInfo.is64 ? 'ok' : 'error';
    if (!javaInfo.is64) text += ' · 64비트가 필요해요';
  }
  status.className = `java-status ${kind}`;
  status.textContent = text;
  status.title = javaInfo.custom && currentSettings && currentSettings.javaPath ? currentSettings.javaPath : '';
  $('java-auto').hidden = !javaInfo.custom;
  drawAdvancedSummary();
}

// 저장된 설정 값을 화면의 각 칸에 채운다. 홈의 플레이 바에 보이는 메모리도 같이 맞춘다.
export function fillSettings(s: Json) {
  currentSettings = s;
  $('set-close-on-launch').checked = s.closeOnLaunch;
  $('set-hide-to-tray').checked = s.hideToTray;
  $('set-close-to-tray').checked = s.closeToTray;
  $('set-fullscreen').checked = s.fullScreen;
  $('size-chips').closest('.card').classList.toggle('fullscreen-on', s.fullScreen); // 전체 화면이면 창 크기 칸을 흐리게
  $('set-auto-connect').checked = s.autoConnect;
  $('set-play-after-update').checked = s.playAfterUpdate;
  $('set-backup-worlds').checked = s.backupWorlds;
  $('set-preview-channel').checked = s.previewChannel;
  drawSizeChips(s);
  $('set-max-ram').value = s.maxRam;
  if (settingsMeta) drawRamValue(s.maxRam);
  fillMinRamOptions(s.maxRam, s.minRam, s.minRamAuto);
  $('set-jvm-args').value = s.jvmArgs;
  $('set-auto-check').checked = s.autoCheckUpdate;
  if (settingsMeta) setInfo('version', `v${settingsMeta.info.launcherVersion}`);
  drawAdvancedSummary();
  play.maxRam = s.maxRam;
  play.playAfterUpdate = s.playAfterUpdate; // 홈의 업데이트 버튼이 하는 일이 바뀐다
  play.backupWorlds = s.backupWorlds; // 첫 업데이트 전 백업 안내를 띄울지 정하는 데 쓴다
  play.backupNoticeSeen = s.backupNoticeSeen;
  renderPlay();
}

// 저장 결과를 화면 위쪽에 잠깐 보여 준다 (바꿨는데 아무 표시가 없으면 저장됐는지 알 수 없어서)
let settingsToastTimer: Json = null;
function showSettingsToast(text: string, failed = false) {
  const toast = $('settings-toast');
  toast.textContent = text;
  toast.classList.toggle('failed', failed);
  toast.hidden = false;
  clearTimeout(settingsToastTimer);
  settingsToastTimer = setTimeout(() => (toast.hidden = true), failed ? 5000 : 1800);
}

// 함께 켤 수 없는 두 스위치: 하나를 켜면 메인 프로세스가 다른 하나를 끈다. 말없이 꺼지면 헷갈리니 알려 준다.
const SWITCH_NAMES = { closeOnLaunch: '런처 닫기', hideToTray: '트레이로 숨기기' };

export async function saveSettings(changes: Json) {
  const before = currentSettings;
  try {
    const saved = await window.launcher.setSettings(changes);
    fillSettings(saved);
    const flipped = before ? Object.keys(SWITCH_NAMES).find((key) => !(key in changes) && before[key] && !saved[key]) : null;
    showSettingsToast(flipped ? `저장됐어요 · '${(SWITCH_NAMES as Record<string, string>)[flipped]}'는 같이 켤 수 없어서 껐어요` : '저장됐어요');
  } catch {
    // 저장에 실패해도 화면이 멈추지 않게, 저장되어 있는 값으로 되돌려 보여 준다.
    fillSettings((await window.launcher.getSettings()).settings);
    showSettingsToast('저장하지 못했어요. 원래 값으로 돌려놨어요. 다시 해 보세요.', true);
  }
}

export async function loadSettingsScreen() {
  try {
    const data = await window.launcher.getSettings();
    settingsMeta = data;
    buildRamTicks();
    const managed = data.info.managed !== false;
    // "바로 접속" 설정은 RPG 서버 인스턴스용이다. 다른 인스턴스는 인스턴스 설정의 "서버 자동 접속"에서 정한다.
    $('set-server-label').textContent = managed ? `${data.info.server}에 바로 들어가요` : '다른 인스턴스는 인스턴스 설정의 "서버 자동 접속"에서 정해요.';
    const serverValue = document.querySelector<HTMLElement>('[data-info="server"]')!;
    serverValue.hidden = !managed;
    const serverLabel = (serverValue.previousElementSibling as HTMLElement | null);
    if (serverLabel) serverLabel.hidden = !managed; // "서버 주소" 줄 이름
    $('set-data-folder').value = data.info.dataFolder;
    $('set-data-folder').title = data.info.dataFolder;
    refreshLibraryInfo();
    $('update-version').textContent = data.info.launcherVersion;
    setInfo('minecraft', data.info.minecraft);
    setInfo('instance', data.info.instance);
    setInfo('server', data.info.server);
    fillSettings(data.settings);
    $('java-message').hidden = true;
  } catch {
    $('set-total-ram').textContent = '설정을 불러오지 못했어요.';
  }
  refreshJavaInfo();
  // 서버 인스턴스가 아니면 서버 목록이 없으므로, 인스턴스에 적어 둔 모드팩 정보를 보여 준다
  if (settingsMeta && settingsMeta.info.managed === false) {
    const pack = settingsMeta.info.pack;
    setInfo('pack', pack ? `${pack.title} ${pack.version}`.trim() : '없음 (직접 만든 인스턴스)');
    return;
  }
  // 모드팩 이름은 서버 목록에서 가져온다 (60초 동안은 기억된 목록을 쓴다). 못 가져와도 설정 화면은 그대로 쓴다.
  window.launcher
    .getModList(false)
    .then((r) => setInfo('pack', r.ok ? `${r.pack} ${r.version}` : '확인하지 못했어요'))
    .catch(() => setInfo('pack', '확인하지 못했어요'));
}

// 스위치: 누르는 즉시 저장
[
  ['set-close-on-launch', 'closeOnLaunch'],
  ['set-hide-to-tray', 'hideToTray'],
  ['set-close-to-tray', 'closeToTray'],
  ['set-fullscreen', 'fullScreen'],
  ['set-auto-connect', 'autoConnect'],
  ['set-play-after-update', 'playAfterUpdate'],
  ['set-backup-worlds', 'backupWorlds'],
  ['set-auto-check', 'autoCheckUpdate'],
].forEach(([id, key]) => $(id).addEventListener('change', () => saveSettings({ [key]: $(id).checked })));

// 모드팩 먼저 받아 보기: 켜고 끌 때 앱 안의 확인 창으로 한 번 물어본다. 월드 백업이 꺼져 있으면 끌 때 월드가 꼬일 수 있다고 따로 알린다.
// 취소·Esc·바깥 누르기로 닫으면 스위치를 원래대로 돌린다.
const previewDialog = $('preview-dialog');
let previewTurningOn = false;
let previewConfirmed = false;
$('set-preview-channel').addEventListener('change', () => {
  previewTurningOn = $('set-preview-channel').checked;
  previewConfirmed = false;
  const backupOn = Boolean(currentSettings && currentSettings.backupWorlds);
  $('preview-title').textContent = previewTurningOn ? '시험판 모드팩을 먼저 받을까요?' : '정식 모드팩으로 돌아갈까요?';
  $('preview-desc').textContent = previewTurningOn
    ? '아직 충분히 시험하지 않은 모드가 들어 있어서 게임이 꺼지거나 월드에 문제가 생길 수 있어요. 시험해 줄 친구만 켜 주세요.'
    : '다음 게임 시작 때 정식 모드팩으로 맞춰져요. 시험판에만 있던 모드는 지워져요.';
  $('preview-warn').hidden = previewTurningOn || backupOn;
  $('preview-ok').textContent = previewTurningOn ? '켜기' : '끄기';
  previewDialog.showModal();
});
$('preview-cancel').addEventListener('click', () => closeDialog(previewDialog));
$('preview-ok').addEventListener('click', async () => {
  previewConfirmed = true;
  await closeDialog(previewDialog);
  saveSettings({ previewChannel: previewTurningOn });
});
previewDialog.addEventListener('close', () => {
  if (!previewConfirmed) $('set-preview-channel').checked = !previewTurningOn; // 취소하면 스위치를 원래대로
});

// 해상도 직접 입력: 칸을 벗어날 때 저장 (범위를 벗어난 값은 가장 가까운 값으로 바뀌어 다시 채워진다)
$('set-width').addEventListener('change', () => saveSettings({ width: $('set-width').value }));
$('set-height').addEventListener('change', () => saveSettings({ height: $('set-height').value }));

// 메모리 슬라이더: 움직이는 동안은 숫자만 바꾸고, 놓으면 저장한다.
$('set-max-ram').addEventListener('input', () => drawRamValue(Number($('set-max-ram').value)));
$('set-max-ram').addEventListener('change', () => saveSettings({ maxRam: Number($('set-max-ram').value) }));
// 최소 메모리: "자동"을 고르면 최대와 같게, 숫자를 고르면 그 값으로 (자동 표시를 끈다)
$('set-min-ram').addEventListener('change', () => {
  const value = $('set-min-ram').value;
  saveSettings(value === MIN_RAM_AUTO ? { minRamAuto: true } : { minRamAuto: false, minRam: Number(value) });
});

// Java: 파일을 고르면 메인 프로세스가 Java 17 이상인지 확인한 뒤 저장한다. 자동으로 누르면 직접 고른 파일을 지운다.
$('java-pick').addEventListener('click', async () => {
  $('java-pick').disabled = true;
  try {
    const result = await window.launcher.pickJava();
    fillSettings(result.settings);
    $('java-message').hidden = result.ok || result.canceled;
    if (!result.ok && !result.canceled) $('java-message').textContent = result.error;
    await refreshJavaInfo();
  } finally {
    $('java-pick').disabled = false;
  }
});
$('java-auto').addEventListener('click', async () => {
  $('java-message').hidden = true;
  // Java 경로는 일반 설정 저장으로는 바뀌지 않아서, 되돌리기 전용 창구를 쓴다.
  try {
    fillSettings(await window.launcher.resetJava());
  } catch {
    fillSettings((await window.launcher.getSettings()).settings);
  }
  refreshJavaInfo();
});

$('set-jvm-args').addEventListener('change', () => saveSettings({ jvmArgs: $('set-jvm-args').value }));
$('jvm-default').addEventListener('click', () => {
  if (settingsMeta) saveSettings({ jvmArgs: settingsMeta.defaultJvmArgs });
});
$('open-data-folder').addEventListener('click', () => window.launcher.openDataFolder());

// ---- 게임 폴더 위치 ----
const libraryDialog = $('library-dialog');
let libraryMoving = false;

function showLibraryMessage(text: string) {
  $('library-message').textContent = text;
  $('library-message').hidden = !text;
}

function formatBytes(bytes: number) {
  return bytes >= 1024 ** 3 ? `${(bytes / 1024 ** 3).toFixed(1)}GB` : `${Math.max(1, Math.round(bytes / 1024 ** 2))}MB`;
}

export const BACKUP_KEEP = 2; // 월드 백업을 몇 개 남기는지 (Rust game/backup.rs의 KEEP_BACKUPS와 같다). 백업 안내 창(play.ts)도 쓴다.

async function refreshLibraryInfo() {
  try {
    const info = await window.launcher.getLibraryInfo();
    $('set-library-folder').value = info.root;
    $('set-library-folder').title = info.root; // 칸보다 긴 경로는 마우스를 올리면 전체가 보인다
    $('library-missing').hidden = !info.missing;
    // 경로는 한 줄로(넘치면 …), 마우스를 올리면 전체 경로
    const backupPath = `${info.root}\\game\\mylauncher-backups`;
    $('backup-location').textContent = `백업 위치: ${backupPath}`;
    $('backup-location').title = backupPath;
  } catch {
    $('set-library-folder').value = '';
    $('backup-location').textContent = '';
  }
}

$('open-library-folder').addEventListener('click', () => window.launcher.openGameFolder());
$('open-backups-folder').addEventListener('click', () => window.launcher.openBackupsFolder());

// 백업에서 월드 복원: 백업(날짜·버전)을 고르면 그 안의 월드 목록이 바뀌고, 월드를 골라 [복원]을 누르면 메인이 복원한다.
// 화면은 이름 두 개만 보내고, 경로 검사와 안전 백업은 메인이 한다. 목록 글자는 textContent로만 넣는다.
const restoreDialog = $('restore-dialog');
let restoreList: Json[] = [];
const restoreDate = (ms: number) => new Date(ms).toLocaleString('ko-KR', { dateStyle: 'medium', timeStyle: 'short' });
function restoreLabel(b: Json) {
  return b.kind === 'restore' ? `${restoreDate(b.at)} · 복원 전에 옮겨 둔 월드` : `${restoreDate(b.at)} · 모드팩 ${b.from} → ${b.to} 업데이트 전`;
}
function fillRestoreWorlds() {
  const backup = restoreList[$('restore-backup-select').selectedIndex];
  $('restore-world-select').replaceChildren(...(backup ? backup.worlds : []).map((w: Json) => new Option(w, w)));
}
$('restore-backup').addEventListener('click', async () => {
  $('restore-message').hidden = true;
  $('restore-error').hidden = true;
  restoreList = await window.launcher.listBackups();
  $('restore-backup-select').replaceChildren(...restoreList.map((b: Json, i: number) => new Option(restoreLabel(b), String(i))));
  fillRestoreWorlds();
  const empty = restoreList.length === 0;
  $('restore-empty').hidden = !empty;
  $('restore-fields').hidden = empty;
  $('restore-ok').hidden = empty;
  $('restore-ok').disabled = false;
  restoreDialog.showModal();
});
$('restore-backup-select').addEventListener('change', fillRestoreWorlds);
$('restore-cancel').addEventListener('click', () => closeDialog(restoreDialog));
$('restore-ok').addEventListener('click', async () => {
  const backup = restoreList[$('restore-backup-select').selectedIndex];
  const world = $('restore-world-select').value;
  if (!backup || !world) return;
  $('restore-ok').disabled = true;
  $('restore-cancel').disabled = true;
  $('restore-ok').textContent = '복원 중...';
  $('restore-error').hidden = true;
  restoreDialog.dataset.busy = 'true'; // 복원이 끝날 때까지 창이 닫히지 않게 한다
  let result;
  try {
    result = await window.launcher.restoreWorld(backup.name, world);
  } catch (error) {
    result = { ok: false, error: String((error as Error).message || error) };
  } finally {
    delete restoreDialog.dataset.busy;
    $('restore-cancel').disabled = false;
    $('restore-ok').textContent = '복원';
    $('restore-ok').disabled = false;
  }
  if (result.ok) {
    await closeDialog(restoreDialog);
    $('restore-message').textContent = result.safety
      ? `"${world}" 월드를 복원했어요. 이전 월드는 백업 폴더의 ${result.safety}에 옮겨 뒀어요.`
      : `"${world}" 월드를 복원했어요.`;
    $('restore-message').hidden = false;
  } else {
    $('restore-error').textContent = `${result.error} (지금 월드는 그대로예요.)`;
    $('restore-error').hidden = false;
  }
});

// 위치 바꾸기: 폴더를 고르면 메인이 검사하고, 통과하면 확인 창을 띄운다. 경로는 메인이 기억해서 "옮기기"에서 쓴다.
$('change-library-folder').addEventListener('click', async () => {
  showLibraryMessage('');
  const picked = await window.launcher.pickLibraryFolder();
  if (picked.canceled) return;
  if (!picked.ok) {
    showLibraryMessage(picked.error);
    return;
  }
  $('library-dialog-text').textContent =
    picked.bytes > 0
      ? `게임 파일 약 ${formatBytes(picked.bytes)}를 아래 폴더로 옮겨요. 옮기는 동안에는 게임을 켤 수 없어요.\n${picked.root}`
      : `게임 폴더 위치를 아래로 바꿔요.\n${picked.root}`;
  $('library-dialog-error').hidden = true;
  $('library-progress').hidden = true;
  $('library-ok').disabled = false;
  $('library-cancel').textContent = '취소';
  libraryDialog.showModal();
});

// 게임 폴더 용량 보기와 로그·충돌 보고서 정리. 월드·모드·백업은 건드리지 않는다.
let libraryUsageBusy = false;
async function refreshLibraryUsage() {
  if (libraryUsageBusy) return;
  libraryUsageBusy = true;
  const text = $('library-usage-text');
  text.hidden = false;
  text.textContent = '용량을 계산하는 중…';
  try {
    const result = await window.launcher.getLibraryUsage();
    if (!result.ok) throw new Error(result.error);
    const { total, items, instances, shared, activeName } = result.usage;
    // 첫 줄: 전체와 인스턴스별, 둘째 줄: 고른 인스턴스의 세부
    const perInstance = (instances || []).filter((i: Json) => i.bytes > 0).sort((a: Json, b: Json) => b.bytes - a.bytes).map((i: Json) => `${i.name} ${formatBytes(i.bytes)}`);
    const first = [`전체 ${formatBytes(total)}`, ...perInstance, shared > 0 ? `공용 게임 파일·Java ${formatBytes(shared)}` : ''].filter(Boolean).join(' · ');
    const detail = items.filter((i: Json) => i.bytes > 0 && i.key !== 'game' && i.key !== 'java').map((i: Json) => `${i.label} ${formatBytes(i.bytes)}`).join(' · ');
    text.style.whiteSpace = 'pre-line';
    text.textContent = detail ? `${first}\n고른 인스턴스(${activeName || ''}): ${detail}` : first;
    $('library-clean-btn').hidden = !((items.find((i: Json) => i.key === 'logs') || {}).bytes > 0);
  } catch {
    text.textContent = '용량을 계산하지 못했어요.';
  } finally {
    libraryUsageBusy = false;
  }
}

$('library-clean-btn').addEventListener('click', async () => {
  const button = $('library-clean-btn');
  const text = $('library-usage-text');
  button.disabled = true;
  try {
    const result = await window.launcher.cleanLibraryLogs();
    text.hidden = false;
    if (result.ok) {
      await refreshLibraryUsage(); // 줄어든 용량을 바로 다시 보여 준다
      text.textContent += ` (로그·충돌 보고서 ${result.count}개를 지워서 ${formatBytes(result.freed)}를 비웠어요.)`;
      button.hidden = true;
    } else {
      text.textContent = result.error;
    }
  } catch {
    text.hidden = false;
    text.textContent = '정리하지 못했어요.';
  } finally {
    button.disabled = false;
  }
});

window.launcher.onLibraryProgress(({ done, total }) => {
  $('library-progress').hidden = false;
  $('library-progress-fill').style.transform = `scaleX(${total > 0 ? done / total : 0})`;
});

// 옮기는 중에는 "취소"가 옮기기를 멈추고, 아닐 때는 창만 닫는다.
$('library-cancel').addEventListener('click', () => {
  if (libraryMoving) window.launcher.cancelLibraryMove();
  else closeDialog(libraryDialog);
});

$('library-ok').addEventListener('click', async () => {
  libraryMoving = true;
  $('library-ok').disabled = true;
  $('library-cancel').textContent = '옮기기 취소';
  $('library-dialog-error').hidden = true;
  $('library-progress-fill').style.transform = 'scaleX(0)';
  const result = await window.launcher.moveLibrary();
  libraryMoving = false;
  if (result.ok) {
    await closeDialog(libraryDialog);
    showLibraryMessage(result.leftover > 0 ? '새 위치로 바꿨어요. 옛 폴더 일부는 지우지 못했어요. 직접 지워 주세요.' : '게임 폴더를 옮겼어요.');
  } else {
    // 실패하거나 취소해도 원본은 그대로다.
    $('library-dialog-error').textContent = `${result.error} (원래 폴더는 그대로예요.)`;
    $('library-dialog-error').hidden = false;
    $('library-progress').hidden = true;
    $('library-cancel').textContent = '닫기';
  }
  refreshLibraryInfo();
});
