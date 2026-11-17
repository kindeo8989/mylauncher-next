import { refreshAccount, loginRunning, doLogin, doLogout } from './account';
import { $, makeEl } from './common';
import { addLog } from '../lib/logStore';
import type { Json } from './types';
import { iconEl } from './common';
import { loadModList, onModResult, setDownloadState } from '../lib/modsStore';
import { formatSize, patchDate } from '../lib/format';
import { showPage, refreshNavButtons, pages } from './nav-bridge';
import { closeDialog, topDialog } from '../lib/ui';
import { getInstalledModpack, setInstalledModpack } from '../lib/launcherInfo';
import { showSettingsTab, getSettingsData, setSettingsData, getSettings, subscribeSettings, fillSettings, saveSettings, BACKUP_KEEP, type SettingsData } from '../lib/settingsStore';
import { formatRam } from '../lib/format';
import { normalizeVersion, decideWhatsNew, cleanWhatsNewNotes } from './whatsnew';

// ---- 비정상 종료 안내와 문제 보고 ----
// 문제 보고 파일을 만들고 결과 글을 돌려준다 (안내 창과 로그 화면 버튼이 같이 쓴다). 파일은 메인이 저장하고 탐색기에서 보여 준다.
async function makeProblemReport() {
  try {
    const result = await window.launcher.makeProblemReport();
    return result.ok ? `저장했어요: ${result.fileName} (탐색기에서 열었어요)` : result.error;
  } catch {
    return '문제 보고 파일을 만들지 못했어요.';
  }
}

const crashDialog = $('crash-dialog');
let crashHasReport = false;
let crashReportSaved = false; // 문제 보고 파일이 저장되어 있으면 "폴더 열기", 아니면 "만들기"

function renderCrashReportButton() {
  $('crash-report').textContent = crashReportSaved ? '보고 파일 폴더 열기' : '보고 파일 만들기';
  // innerHTML은 쓰지 않는다 (보안상 쓰지 않는다). 굵은 글자는 태그를 직접 만들어 붙인다.
  const bold = document.createElement('b');
  bold.textContent = '문제 보고 파일';
  $('crash-hint').replaceChildren(
    bold,
    crashReportSaved
      ? '을 저장해 뒀어요. 친구나 관리자에게 이 파일을 보내 주세요. 로그와 오류 기록이 파일 하나에 들어 있어요.'
      : '을 저장하지 못했어요. 아래 버튼으로 다시 만들어 친구나 관리자에게 보내 주세요.',
  );
}

// 자동으로 찾은 흔한 원인을 안내 창에 보여 준다. 글자는 textContent로만 넣는다.
function renderCrashCauses(causes: Json) {
  const list = Array.isArray(causes) ? causes : [];
  const box = $('crash-causes');
  box.hidden = list.length === 0;
  box.replaceChildren(
    ...(list.length > 0 ? [makeEl('p', 'crash-causes-head', '가능성이 높은 원인 (자동 분석이라 틀릴 수 있어요)')] : []),
    ...list.map((cause) => {
      const item = makeEl('div', 'crash-cause');
      item.append(makeEl('b', '', String(cause.title)), makeEl('span', '', String(cause.advice)));
      return item;
    }),
  );
}

window.launcher.onGameCrashed(({ code, crashReport, reportSaved, causes }) => {
  crashHasReport = Boolean(crashReport);
  crashReportSaved = reportSaved === true;
  renderCrashReportButton();
  renderCrashCauses(causes);
  const codeText = code === null ? '게임을 실행하지 못했어요' : `종료 코드 ${code}`;
  $('crash-desc').textContent = crashHasReport
    ? `오류 보고서가 만들어졌어요. (${codeText})`
    : `오류 보고서는 없어요. 대신 게임 로그를 볼 수 있어요. (${codeText})`;
  $('crash-open-label').textContent = crashHasReport ? '오류 보고서 열기' : '게임 로그 열기';
  $('crash-copy-label').textContent = crashHasReport ? '오류 보고서 복사' : '게임 로그 복사';
  $('crash-status').textContent = '';
  if (!crashDialog.open) crashDialog.showModal();
});

$('crash-open').addEventListener('click', async () => {
  const error = await window.launcher.openCrashReport();
  $('crash-status').textContent = error ? error : '';
});
$('crash-copy').addEventListener('click', async () => {
  const ok = await window.launcher.copyCrashReport();
  $('crash-status').textContent = ok ? '복사했어요. 디스코드 등에 붙여 넣을 수 있어요.' : '복사할 내용이 없어요.';
});
$('crash-report').addEventListener('click', async () => {
  $('crash-report').disabled = true;
  if (crashReportSaved) {
    const error = await window.launcher.showProblemReport().catch(() => '폴더를 열지 못했어요.');
    $('crash-status').textContent = error || '탐색기에서 보고 파일을 열었어요.';
  } else {
    $('crash-status').textContent = '만드는 중…';
    const text = await makeProblemReport();
    $('crash-status').textContent = text;
    crashReportSaved = text.startsWith('저장했어요');
    renderCrashReportButton();
  }
  $('crash-report').disabled = false;
});
$('crash-close').addEventListener('click', () => closeDialog(crashDialog));

// 로그 화면의 "문제 보고" 버튼: 게임이 꺼지지 않은 문제도 보낼 수 있게. 결과는 버튼 글자로 잠깐 알려 준다.
const logReportLabel = $('log-report-label');
let logReportTimer: Json = null;
$('log-report').addEventListener('click', async () => {
  $('log-report').disabled = true;
  logReportLabel.textContent = '만드는 중…';
  const text = await makeProblemReport();
  $('log-report').disabled = false;
  logReportLabel.textContent = text.startsWith('저장했어요') ? '저장했어요' : '만들지 못했어요';
  clearTimeout(logReportTimer);
  logReportTimer = setTimeout(() => (logReportLabel.textContent = '문제 보고'), 2500);
});

// ---- 홈: 하단 플레이 바 ----
// 플레이 버튼 하나가 상황에 맞게 바뀐다: 로그인 필요 / 새 버전 있음 / 최신 / 준비·받는 중 / 실행 중.
// 런처 자신의 새 버전이 설치 준비를 마쳤는지 (사이드바 점 표시용)
let launcherUpdateReady = false;
let lastUpdateState: any = { status: 'idle' }; // 마지막으로 받은 런처 업데이트 상태 (홈 알약을 다시 그릴 때 쓴다)
export const play: Record<string, any> = {
  account: null, // 로그인한 이름 (없으면 null)
  running: false, // 게임 시작을 눌러서 끝날 때까지 true
  mode: 'play', // 'play'(다 받고 게임 실행) 또는 'update'(업데이트만 하기)
  phase: 'idle', // 'prep'(받는 중·준비 중) 또는 'playing'(게임 창이 뜬 뒤)
  progress: null, // 받는 중 진행률(0~100), 모르면 null
  speed: null, // 받기 속도·남은 시간 글자 ("3.4MB/s · 약 2분 남음"), 모르면 null
  stage: null, // 지금 하는 일의 이름 ("Java 받는 중", "게임 파일 받는 중", "Forge 설치 중", "모드 받는 중" 등). 모르면 null
  installed: null, // 게임(Minecraft + Forge)이 깔려 있는지. 아직 모르면 null
  cancelling: false, // 취소를 눌러서 멈추는 중인지
  update: 'pending', // 'pending'(확인 전) / 'ok'(최신) / 'new'(바뀐 모드 있음) / 'failed'(목록을 못 가져옴)
  error: false, // 지난 시작이 오류로 끝났는지
  errorText: '', // 그 오류 줄의 글자 ("오류: " 뒤). 쉬운 설명으로 바꿔 보여 주는 데 쓴다
  maxRam: 4096,
  playAfterUpdate: false, // 설정의 "업데이트 후 바로 게임 시작"
  backupWorlds: false, // 설정의 "모드팩 업데이트 전에 월드 백업"
  backupNoticeSeen: false, // 첫 업데이트 전 백업 안내를 이미 봤는지
  serverVersion: null, // 서버 모드 목록의 모드팩 버전
  packUpdate: null, // 고른 인스턴스의 모드팩(Modrinth·CurseForge·FTB)에 새 버전이 있으면 그 버전 이름
};

// 설정이 바뀌면 홈의 플레이 바도 맞춘다: 메모리 표시, 업데이트 버튼이 하는 일, 첫 업데이트 전 백업 안내를 띄울지
let lastSettings = getSettings();
subscribeSettings(() => {
  settingsMeta = getSettingsData();
  const s = getSettings();
  if (!s || s === lastSettings) return;
  lastSettings = s;
  play.maxRam = s.maxRam;
  play.playAfterUpdate = s.playAfterUpdate;
  play.backupWorlds = s.backupWorlds;
  play.backupNoticeSeen = s.backupNoticeSeen;
  renderPlay();
});

// 사이드바 아래 점: 서버 모드가 바뀌었거나, 런처 새 버전이 준비됐거나, 고른 인스턴스의 모드팩에 새 버전이 있을 때
function updateNavDot() {
  $('nav-update-dot').hidden = play.update !== 'new' && !launcherUpdateReady && !play.packUpdate;
}

// 지금 고른 인스턴스가 서버 모드 목록으로 관리되는 기본 인스턴스인지 (정보를 아직 못 읽었으면 그렇다고 본다)
export function isManagedInstance() {
  return !settingsMeta || settingsMeta.info.managed !== false;
}

// 설정 화면이 받아 둔 설정 정보 (설정 저장소가 바뀔 때마다 따라간다)
let settingsMeta: SettingsData | null = getSettingsData();

// 고른 인스턴스에 맞춰 홈 화면을 맞춘다: 버전 줄, 서버 상태 알약, 메모리, 모드팩 새 버전 확인.
export async function applyInstanceInfo(data: Json) {
  setSettingsData(data);
  const info = data.info;
  // 홈 큰 제목 아래 줄. 인스턴스 이름은 바로 위 인스턴스 버튼에 있으니 버전만 쓴다
  document.querySelectorAll<HTMLElement>('[data-info="loader"]').forEach((el) => (el.textContent = `마인크래프트 ${info.minecraft} · ${info.forge}`));
  // 서버 상태는 늘 보인다. 다른 인스턴스를 고른 동안에는 서버로 돌아가는 버튼을 붙인다 (서버가 홈에서 사라지지 않게)
  $('server-return').hidden = info.managed !== false;
  window.dispatchEvent(new Event('mylauncher:instance')); // 홈의 인스턴스 알약(React)이 이름을 다시 읽는다
  play.maxRam = info.maxRam || data.settings.maxRam;
  play.packUpdate = null;
  updateNavDot();
  renderPlay();
  if (!info.pack) return;
  try {
    const r = await window.launcher.checkPackUpdate(info.instanceId);
    // 확인하는 사이에 다른 인스턴스로 바꿨으면 버린다
    if (settingsMeta === data && r && r.ok && r.hasUpdate) play.packUpdate = (r.latest && (r.latest.number || r.latest.name)) || '새 버전';
  } catch {
    // 확인하지 못해도 플레이는 그대로 할 수 있다
  }
  updateNavDot();
  renderPlay();
}

// 시작이 오류로 끝났을 때 이유를 쉬운 말로 바꾼다. retry는 "받다가 멈춘 것이라 다시 받으면 이어서 된다"는 뜻이다.
// 이미 받은 정상 파일은 건너뛰고 깨졌거나 못 받은 파일만 받는 구조라서, 버튼을 다시 누르면 된다.
function explainStartError(text: string) {
  const t = String(text || '').toLowerCase();
  if (/불안정|서버 응답 오류|\(5\d\d\)|\b50[234]\b/.test(t)) return { reason: '서버가 잠깐 불안정했어요', retry: true };
  if (/시간 초과|연결|dns|받기 실패|인터넷|끊/.test(t)) return { reason: '인터넷이 끊겼거나 느려요', retry: true };
  if (/디스크|공간/.test(t)) return { reason: '디스크 공간이 모자라요', retry: false };
  if (/로그인|만료/.test(t)) return { reason: '로그인을 다시 해야 해요', retry: false };
  return { reason: '예상하지 못한 문제가 있었어요', retry: false };
}

// 단계별 안내 줄 (받는 중 플레이 바의 둘째 줄)
const STAGE_HINT = {
  'Java 받는 중': 'Mojang 서버에서 받아요 · 처음 한 번만, 약 50~100MB',
  '게임 파일 받는 중': '마인크래프트 본체 · 처음에는 수백 MB라 몇 분 걸려요',
  '모드 로더 설치 중': '모드 로더(Forge·Fabric 등)를 설치해요 · 몇 분 걸릴 수 있어요',
  '모드팩 받는 중': '모드팩의 모드와 설정을 받아요',
  '모드 확인 중': '서버의 모드 목록과 맞춰 봐요',
  '모드 받는 중': '서버의 모드를 받아요',
};

// 받기 속도를 재는 단계 (메인 프로세스가 로그 줄에 속도를 붙이는 단계와 같다)
const SPEED_STAGES = ['Java 받는 중', '게임 파일 받는 중', '모드 받는 중', '모드팩 받는 중'];

// 게임이 아직 안 깔려 있거나 모드팩을 한 번도 못 받았으면 "업데이트"가 아니라 "다운로드"다.
function needsDownload() {
  return play.installed === false || (play.update === 'new' && !getInstalledModpack());
}

// 게임이 깔려 있는지 메인 프로세스에 물어 둔다 (버튼 글자가 "다운로드"인지 "업데이트"인지 정하려고)
export async function refreshInstalled() {
  try {
    play.installed = await window.launcher.isGameInstalled();
  } catch {
    play.installed = null;
  }
  renderPlay();
}

// 모드 목록 결과로 "새 버전 있음"을 판단한다: 필수 모드가 최신이 아니거나, 켜 둔 선택 모드를 아직 못 받았을 때.
export function updateFromModList(result: Json) {
  if (!result.ok) play.update = 'failed';
  else {
    // 패치노트의 "내 버전" 표시도 같은 결과로 맞춘다
    setInstalledModpack(result.installedVersion || null);
    play.serverVersion = result.version || null; // 플레이 바의 "모드팩 내 버전 · 새 버전 사용 가능" 줄에 쓴다
    const requiredChanged = result.required.some((mod: Json) => mod.status !== 'installed');
    const optionalToGet = result.optional.some((mod: Json) => mod.pending === 'download');
    const packsToGet = (result.optionalPacks || []).some((p: Json) => p.pending === 'download');
    play.update = requiredChanged || optionalToGet || packsToGet ? 'new' : 'ok';
    // 받을 서버 모드 개수와 크기: 홈 버튼·안내 줄에 보여 준다 (모드 화면의 '받을 모드 N개 · 크기'와 같은 계산)
    const toGet = [
      ...result.required.filter((mod: Json) => mod.status !== 'installed'),
      ...result.optional.filter((mod: Json) => mod.pending === 'download'),
      ...(result.optionalPacks || []).filter((p: Json) => p.pending === 'download'),
    ];
    play.getCount = toGet.length;
    play.getBytes = toGet.reduce((sum, mod) => sum + (mod.size || 0), 0);
  }
  updateNavDot();
  renderPlay();
}

// 한 번만 도는 CSS 애니메이션(class)을 처음부터 다시 돌린다. 끝나면 class를 뗀다.
/** @param {HTMLElement} el @param {string} className */
function replayClass(el: HTMLElement, className: string) {
  el.classList.remove(className);
  void el.offsetWidth;
  el.classList.add(className);
  /** @param {Event} event */
  const done = (event: Event) => {
    if (event.target !== el) return; // 안쪽 요소의 애니메이션이 끝난 것은 무시한다
    el.classList.remove(className);
    el.removeEventListener('animationend', done);
  };
  el.addEventListener('animationend', done);
}

export function renderPlay() {
  const loggedIn = Boolean(play.account);
  const minecraft = settingsMeta ? settingsMeta.info.minecraft : '1.20.1';
  const forge = settingsMeta ? settingsMeta.info.forge : 'Forge 47.4.26';
  const info = `Minecraft ${minecraft} · ${forge} · 메모리 ${formatRam(play.maxRam)}`;
  const managed = isManagedInstance();
  const pack = settingsMeta && settingsMeta.info.pack; // 모드팩에서 만든 인스턴스면 { provider, title, version }
  let mark = 'ok';
  // 기본(서버) 인스턴스는 서버 모드와 맞는지를, 그 밖의 인스턴스는 바로 할 수 있는지를 알려 준다
  let title = managed ? '모두 최신이에요' : play.installed === false ? '처음 실행할 때 설치해요' : '플레이할 준비가 됐어요';
  // 기본 설명 줄: "모드팩 내버전 · 새버전 사용 가능" (새 버전이 있을 때만 금색 부분이 붙는다). 버전을 하나도 모르면 info를 쓴다.
  const mine = getInstalledModpack();
  const latest = play.serverVersion;
  const hasNewer = Boolean(mine && latest && mine !== latest);
  let sub = mine || latest ? `모드팩 ${hasNewer ? mine : mine || latest}` : info;
  let subAccent = hasNewer ? `${latest} 새 버전` : '';
  if (!managed) {
    // 모드팩 인스턴스: "모드팩 이름 버전 · 새 버전" / 직접 만든 인스턴스: 버전·메모리 정보
    sub = pack ? `${pack.title || '모드팩'} ${pack.version || ''}`.trim() : info;
    subAccent = pack && play.packUpdate ? `${play.packUpdate} 새 버전 · 인스턴스 화면에서 업데이트` : '';
  }
  const packSub = sub;
  let label = '플레이';
  let icon = '';
  let busy = false;
  let progress = null;
  let playing = false;
  let cancellable = false; // 받는 중·준비 중일 때만 취소할 수 있다

  if (play.running && play.phase === 'playing') {
    mark = 'running';
    title = '게임 실행 중';
    sub = '게임을 끄면 다시 시작할 수 있어요';
    label = '실행 중';
    busy = true;
    playing = true;
  } else if (play.running) {
    mark = 'running';
    const verifying = play.mode === 'verify';
    const updateOnly = play.mode === 'update' || verifying;
    const fresh = needsDownload();
    const modeNote = verifying ? '게임은 켜지 않아요' : updateOnly ? '다 받아도 게임은 켜지 않아요' : '다 받으면 바로 게임이 켜져요';
    if (play.stage) {
      // 단계 이름이 있으면 그대로 보여 준다: "Java 받는 중", "Forge 설치 중" 등
      title = play.progress === null ? `${play.stage}…` : play.stage;
      // 받는 중에 속도 글자가 아직 없으면(받기 시작 직후 몇 초) "속도 계산 중…"을 보여 준다. Forge 설치는 속도를 재지 않으므로 원래 안내 문구를 쓴다.
      const measuresSpeed = SPEED_STAGES.includes(play.stage) && play.progress !== null;
      sub = play.speed || (measuresSpeed ? '속도 계산 중…' : `${(STAGE_HINT as Record<string, string>)[play.stage] || modeNote}`);
      label = play.progress === null ? `${play.stage}…` : `${play.stage} ${play.progress}%`;
    } else {
      title = verifying ? '파일 검사 중…' : updateOnly ? `${fresh ? '게임 받기' : '모드 받기'} 준비 중…` : '준비하는 중…';
      sub = verifying ? '파일을 확인하고 깨진 것만 다시 받아요 · 게임은 켜지 않아요' : modeNote;
      label = '준비하는 중…';
    }
    busy = true;
    progress = play.progress;
    cancellable = true;
    if (play.cancelling) {
      title = '취소하는 중…';
      sub = '잠깐만 기다려 주세요';
    }
  } else if (!loggedIn && needsDownload()) {
    // 로그인 없이도 게임은 받을 수 있다 (받기만 하고 게임은 켜지 않는다). 플레이할 때만 로그인한다.
    mark = 'update';
    title = '먼저 게임 파일을 받아요';
    // 로그인 안내는 왼쪽 계정 칸이 이미 하므로, 여기서는 무엇을 얼마나 받는지 알려 준다
    sub = managed && play.getCount ? `게임 본체와 서버 모드 ${play.getCount}개 · ${formatSize(play.getBytes)} · 처음 한 번만` : '게임 본체를 받아요 · 처음 한 번만';
    label = '게임 받기';
    icon = '';
  } else if (!loggedIn) {
    // 로그인 안내는 왼쪽 계정 칸("로그인 안 함")과 버튼("Microsoft로 로그인")이 이미 한다.
    // 가운데 칸까지 같은 말을 하지 않고, 게임이 준비됐는지(서버 모드가 최신인지)를 알려 준다.
    if (managed && play.update === 'new') {
      mark = 'update';
      title = '새 서버 모드가 있어요';
      if (play.getCount) sub = `서버 모드 ${play.getCount}개 · ${formatSize(play.getBytes)} · 로그인하면 받아요`;
    } else if (managed && play.update === 'pending') {
      mark = 'login';
      title = '서버 모드 목록을 확인하는 중…';
    } else if (managed && play.update === 'failed') {
      mark = 'login';
      title = '서버 모드 목록을 확인하지 못했어요';
    }
    label = 'Microsoft로 로그인';
    icon = '';
  } else if (play.error) {
    mark = 'error';
    const why = explainStartError(play.errorText);
    title = why.retry ? '받는 중에 멈췄어요' : '지난 시작이 끝까지 가지 못했어요';
    sub = why.retry ? `${why.reason} · 받은 파일은 그대로 쓰고 나머지만 받아요` : `${why.reason} · 자세한 이유는 로그에서 볼 수 있어요`;
    label = why.retry ? '다시 받기' : '다시 시도';
    icon = '\uE72C';
  } else if (managed && play.update === 'new') {
    const fresh = needsDownload();
    mark = 'update';
    title = fresh ? '먼저 게임 파일을 받아요' : '새 버전이 있어요';
    if (play.getCount) sub = `${fresh ? '게임 본체와 ' : ''}서버 모드 ${play.getCount}개 · ${formatSize(play.getBytes)}`;
    label = fresh ? (play.playAfterUpdate ? '받고 시작' : '게임 받기') : play.playAfterUpdate ? '받고 시작' : '모드 받기';
    icon = '';
  } else if (managed && play.update === 'failed') {
    mark = 'login';
    title = '서버 모드 목록을 확인하지 못했어요';
    sub = `${info} · 그래도 시작할 수 있어요`;
  } else if (managed && play.update === 'pending') {
    mark = 'login';
    title = '서버 모드 목록을 확인하는 중…';
  } else if (!managed && play.packUpdate) {
    mark = 'update';
    title = '모드팩 새 버전이 있어요';
  }

  if (sub !== packSub) subAccent = ''; // 다른 상태(실행 중, 받는 중 등)의 문구에는 금색 부분을 붙이지 않는다

  const split = $('play-split');
  const main = $('play-main');
  const markEl = $('play-mark');
  // 상태 종류(최신·받아야 함·실행 중·오류 등)가 바뀌면 제목 글자만 옅게 시작해 또렷해진다(움직이지 않음). 진행률처럼 같은 종류 안에서 바뀌는 글자는 움직이지 않는다.
  const markChanged = markEl.dataset.kind !== undefined && markEl.dataset.kind !== mark;
  markEl.dataset.kind = mark;
  markEl.className = `status-mark ${mark}`;
  $('play-title').textContent = title;
  $('play-title').title = title; // 좁은 창에서 "…"로 줄어도 전체 글을 볼 수 있게
  if (markChanged) replayClass($('play-title'), 'status-swap');
  const subEl = $('play-sub');
  subEl.textContent = subAccent ? `${sub} · ` : sub;
  if (subAccent) subEl.append(makeEl('span', 'sub-accent', subAccent));
  $('play-error-log').hidden = !(play.error && !play.running); // 실패했을 때만 "로그 보기" 링크를 보인다
  $('play-label').textContent = label;
  $('play-icon').textContent = icon;
  $('play-icon').hidden = busy;
  // (받기가 끝나도 버튼을 반짝이지 않는다: 끝났다는 것은 상태 글이 알려 준다)
  split.classList.toggle('busy', busy);
  split.classList.toggle('playing', playing);
  main.classList.toggle('progressing', busy && !playing && progress !== null);
  main.style.setProperty('--p', `${progress ?? 0}%`);
  main.disabled = busy || loginRunning;
  $('play-toggle').disabled = busy;
  // 받는 중에는 ⌄ 대신 취소(X) 버튼이 나온다
  $('play-toggle').hidden = cancellable;
  $('play-cancel').hidden = !cancellable;
  $('play-cancel').disabled = play.cancelling;
  const bar = $('play-progress');
  bar.hidden = progress === null;
  $('play-progress-fill').style.transform = `scaleX(${(progress ?? 0) / 100})`;
  bar.setAttribute('aria-valuenow', String(progress ?? 0)); // 화면 읽기 프로그램용 진행률
  renderHomeUpdate(); // 게임 실행 여부에 따라 런처 설치 버튼을 막거나 푼다
  // 모드 화면의 알약도 받는 중·진행률을 따라간다
  setDownloadState({ running: Boolean(play.running), phase: String(play.phase ?? ''), stage: String(play.stage ?? ''), progress: play.progress ?? null });
}

// mode: 'play'(다 받고 게임 실행) / 'update'(업데이트만 하기) / 'verify'(무결성 검사: 파일을 다 확인하고 게임은 켜지 않음)
let memoryChecking = false; // 메모리 안내를 확인하는 동안 플레이를 또 누르지 않게
export async function startGame(mode: string) {
  closePopups();
  if (play.running || memoryChecking) return;
  // 게임 실행은 로그인해야 한다 (메인 프로세스도 한 번 더 막는다). 업데이트만 하기는 게임을 켜지 않아서 로그인 없이도 된다.
  if (mode === 'play' && !play.account) return;
  // 모드팩 버전이 바뀌는 첫 업데이트인데 월드 백업이 꺼져 있으면, 시작하기 전에 한 번만 알려 준다. (처음 설치는 월드가 없어서 안 띄운다.)
  if (mode !== 'verify' && needsBackupNotice()) {
    openBackupDialog(mode);
    return;
  }
  // 게임을 켤 때만: 최대 메모리가 모드팩 권장값보다 작으면 먼저 물어본다
  if (mode === 'play') {
    memoryChecking = true;
    let advice = null;
    try {
      advice = await window.launcher.getMemoryAdvice();
    } catch {
      advice = null; // 확인하지 못해도 게임 시작은 막지 않는다
    }
    memoryChecking = false;
    if (advice && memoryAdviceSkipped !== advice.recommended) {
      openMemoryDialog(advice);
      return;
    }
  }
  launchGame(mode);
}

// ---- 월드 백업 안내 창 ----
// 백업은 기본이 꺼져 있어서, 켜는 걸 모르는 채 모드팩이 바뀌면 월드를 되돌릴 방법이 없다. 첫 업데이트 전에 한 번만 알려 주고, 어느 쪽을 고르든 다시 묻지 않는다.
const backupDialog = $('backup-dialog');
let backupNoticeMode: Json = null;

function needsBackupNotice() {
  const changing = Boolean(getInstalledModpack() && play.serverVersion && getInstalledModpack() !== play.serverVersion);
  return changing && play.update === 'new' && !play.backupWorlds && !play.backupNoticeSeen;
}

async function openBackupDialog(mode: string) {
  backupNoticeMode = mode;
  $('backup-desc').textContent = `모드팩이 ${getInstalledModpack()}에서 ${play.serverVersion}(으)로 바뀌어요. 모드가 바뀐 뒤에는 월드가 깨질 수도 있어요.`;
  $('backup-keep').textContent = String(BACKUP_KEEP);
  $('backup-where').textContent = '';
  try {
    const info = await window.launcher.getLibraryInfo();
    $('backup-where').textContent = `백업 위치: ${info.root}\\game\\mylauncher-backups`;
  } catch {
    $('backup-where').textContent = '백업 위치: 게임 폴더의 mylauncher-backups';
  }
  backupDialog.showModal();
}

async function finishBackupDialog(turnOn: Json) {
  $('backup-on').disabled = true;
  $('backup-skip').disabled = true;
  try {
    fillSettings(await window.launcher.setSettings(turnOn ? { backupWorlds: true, backupNoticeSeen: true } : { backupNoticeSeen: true }));
  } catch {
    play.backupNoticeSeen = true; // 저장하지 못해도 이번에는 다시 묻지 않고 계속한다
  }
  $('backup-on').disabled = false;
  $('backup-skip').disabled = false;
  await closeDialog(backupDialog);
  const mode = backupNoticeMode;
  backupNoticeMode = null;
  if (mode) startGame(mode);
}
$('backup-on').addEventListener('click', () => finishBackupDialog(true));
$('backup-skip').addEventListener('click', () => finishBackupDialog(false));

function launchGame(mode: string) {
  play.error = false;
  play.mode = mode;
  window.launcher.startGame(mode);
}

// ---- 메모리 안내 창 ----
// "그대로 시작"을 고르면 런처를 끌 때까지 같은 권장값으로는 다시 묻지 않는다.
const memoryDialog = $('memory-dialog');
let memoryAdviceSkipped: Json = null;
let memoryAdviceShown: Json = null;

function openMemoryDialog(advice: Json) {
  memoryAdviceShown = advice;
  const base = `모드팩 권장 메모리는 ${formatRam(advice.recommended)}인데, 지금 최대 메모리는 ${formatRam(advice.current)}예요.`;
  $('memory-desc').textContent = advice.limited
    ? `${base} 이 PC에서는 ${formatRam(advice.target)}까지 올릴 수 있어요. 부족하면 게임이 느려지거나 튕길 수 있어요.`
    : `${base} 부족하면 게임이 느려지거나 튕길 수 있어요.`;
  $('memory-apply').textContent = `${formatRam(advice.target)}로 바꾸고 시작`;
  memoryDialog.showModal();
}

$('memory-keep').addEventListener('click', async () => {
  memoryAdviceSkipped = memoryAdviceShown.recommended;
  await closeDialog(memoryDialog);
  launchGame('play');
});
$('memory-apply').addEventListener('click', async () => {
  $('memory-apply').disabled = true;
  try {
    if (memoryAdviceShown.instanceId) {
      // 모드팩 인스턴스(또는 메모리를 따로 정한 인스턴스): 이 인스턴스의 메모리만 바꾼다
      await window.launcher.setInstanceMaxRam(memoryAdviceShown.instanceId, memoryAdviceShown.target);
      applyInstanceInfo(await window.launcher.getSettings());
    } else fillSettings(await window.launcher.setSettings({ maxRam: memoryAdviceShown.target }));
  } catch {
    // 저장하지 못하면 지금 설정 그대로 시작한다
  }
  $('memory-apply').disabled = false;
  await closeDialog(memoryDialog);
  launchGame('play');
});

$('play-main').addEventListener('click', () => {
  if (play.running) return;
  if (!play.account) {
    if (needsDownload())
      startGame('update'); // 로그인 없이 받기만 한다
    else doLogin();
  }
  // 새 버전이 있으면 기본은 업데이트만 하고 게임은 켜지 않는다. 설정에서 "업데이트 후 바로 게임 시작"을 켰으면 받은 뒤 게임까지 켠다.
  else if (play.update === 'new' && !play.playAfterUpdate) startGame('update');
  else startGame('play');
});
$('start-verify').addEventListener('click', () => startGame('verify'));
$('open-game-folder').addEventListener('click', () => {
  closePopups();
  window.launcher.openGameFolder();
});
// 취소(X): 받는 중·준비 중인 게임 시작을 멈춘다. 이미 게임 창이 뜬 뒤에는 메인 프로세스가 받아들이지 않는다.
$('play-cancel').addEventListener('click', async () => {
  if (!play.running || play.phase !== 'prep' || play.cancelling) return;
  play.cancelling = true;
  renderPlay();
  let accepted = false;
  try {
    accepted = await window.launcher.cancelGame();
  } catch {
    accepted = false;
  }
  if (!accepted) {
    play.cancelling = false; // 받아들여지지 않았다 (이미 시작됐거나 끝났다)
    renderPlay();
  }
});

// 위로 펼쳐지는 작은 메뉴 두 개(계정, 다른 시작 방법): 버튼으로 열고, 바깥을 누르거나 Esc를 누르면 닫는다.
export const popups = [
  { button: $('account-chip'), menu: $('account-menu') },
  { button: $('play-toggle'), menu: $('play-menu') },
  { button: $('net-pill'), menu: $('net-menu') }, // 홈 위쪽 "연결 상태" 알약 (아래로 펼쳐진다)
];
// 메뉴가 열려 있는지 (닫히는 애니메이션 중인 메뉴는 이미 닫힌 것으로 본다)
export const isPopupOpen = (popup: Json) => !popup.menu.hidden && !popup.menu.classList.contains('closing');

function showPopup(popup: Json) {
  popup.token = (popup.token || 0) + 1; // 닫히는 중이었다면 그 닫기는 취소된다
  popup.menu.classList.remove('closing');
  popup.menu.hidden = false; // 나타나는 애니메이션(menu-in)은 CSS가 hidden이 풀릴 때 돌린다
  popup.button.setAttribute('aria-expanded', 'true'); // 화살표(⌄)는 이 값을 보고 뒤집힌다
}

// 바로 숨기지 않고 사라지는 애니메이션(.closing)이 끝난 뒤에 숨긴다. 화살표는 바로 원래대로 돌아온다.
async function hidePopup(popup: Json) {
  popup.button.setAttribute('aria-expanded', 'false');
  if (!isPopupOpen(popup)) return;
  const token = (popup.token = (popup.token || 0) + 1);
  popup.menu.classList.add('closing');
  await Promise.all(popup.menu.getAnimations().map((animation: Json) => animation.finished.catch(() => {})));
  if (popup.token !== token) return; // 그 사이에 다시 열렸다
  popup.menu.classList.remove('closing');
  popup.menu.hidden = true;
}

export function closePopups(except: (typeof popups)[number] | null = null) {
  for (const popup of popups) {
    if (popup !== except) hidePopup(popup);
  }
}
popups.forEach((popup) => {
  popup.button.addEventListener('click', (event: Event) => {
    event.stopPropagation();
    closePopups(popup);
    if (isPopupOpen(popup)) hidePopup(popup);
    else showPopup(popup);
  });
});
document.addEventListener('click', (event) => {
  if (!popups.some((popup) => popup.menu.contains(event.target))) closePopups();
});
// 설정은 창이 아니라 화면이라 닫기(X) 버튼이 없다. 왼쪽 메뉴나 Esc로 다른 화면에 간다.
// Esc: 열린 작은 메뉴나 창이 있으면 그것만 닫고, 없으면 홈이 아닌 화면(모드·스크린샷·패치노트·로그·설정)에서 홈으로 돌아간다.
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape') return;
  // React 화면의 열린 메뉴(인스턴스 ⋯, 홈 인스턴스 고르기)는 그 메뉴가 Esc로 닫는다. 여기서 화면까지 옮기면 안 된다
  if (document.querySelector<HTMLElement>('[aria-haspopup="menu"][aria-expanded="true"]:not(#account-chip):not(#play-toggle):not(#net-pill)')) return;
  const field = document.activeElement;
  // 글자 입력칸에 글이 있으면 Esc는 입력칸 비우기용이라서 화면은 옮기지 않는다
  if (field instanceof HTMLInputElement && field.value !== '') return;
  const popupOpen = popups.some(isPopupOpen);
  closePopups();
  if (popupOpen || document.querySelector<HTMLElement>('dialog[open]')) return;
  const current = [...pages].find((page) => !page.hidden);
  if (current && current.dataset.page !== 'home') showPage('home');
});

$('account-menu-settings').addEventListener('click', () => {
  closePopups();
  showPage('settings');
  showSettingsTab('account');
});
$('account-menu-login').addEventListener('click', () => {
  closePopups();
  doLogin();
});
$('account-menu-logout').addEventListener('click', () => {
  closePopups();
  doLogout();
});

// 게임 진행 상황은 로그 줄로 온다. 받는 중 %와 "게임 프로세스 시작" 줄에서 플레이 바 상태를 읽는다.
function readPlayLog(text: string) {
  const step = /^단계: (.+)$/.exec(text); // 새 단계가 시작됐다
  const percent = /^(Java 받는 중|게임 파일 받는 중|모드 로더 설치 중|모드 받는 중|모드팩 받는 중)\.\.\. (\d{1,3})%(?: · (.+))?/.exec(text);
  if (step) {
    play.stage = step[1];
    play.progress = null;
    play.speed = null;
  } else if (percent) {
    play.stage = percent[1];
    play.progress = Math.min(100, Number(percent[2]));
    play.speed = percent[3] || null;
  } else if (text.startsWith('게임 프로세스 시작')) play.phase = 'playing';
  else if (text.startsWith('오류:')) {
    play.error = true;
    play.errorText = text.slice(3).trim();
  }
  else return;
  renderPlay();
}

$('play-error-log').addEventListener('click', () => showPage('log'));

// 모드 목록 결과가 정해질 때마다 홈의 플레이 버튼과 사이드바 점도 같은 결과로 맞춘다 (lib/modsStore.ts)
onModResult((result) => updateFromModList(result));
// 모드 화면의 [모드 받기]: 홈의 [업데이트]처럼 받기만 하고 게임은 켜지 않는다 (로그인 없이도 된다)
window.addEventListener('mylauncher:start-update', () => startGame('update'));

window.launcher.onLog((text) => {
  addLog(text);
  readPlayLog(text);
});
window.launcher.onState((state) => {
  const running = state === 'running';
  play.running = running;
  document.documentElement.classList.toggle('game-running', running); // 게임 중에는 홈 배경 움직임을 멈춘다 (hero-slideshow.ts, home.css)
  play.phase = 'prep';
  play.progress = null;
  play.speed = null;
  play.stage = null;
  play.cancelling = false;
  renderPlay();
  // 게임이 끝났으면 모드 상태가 바뀌었을 수 있으니 서버 목록을 새로 확인한다.
  if (!running) {
    refreshInstalled(); // 방금 게임을 받았을 수 있으니 버튼 글자를 다시 정한다
    loadModList(true);
  }
});

// ---- 런처 업데이트 뒤 "바뀐 점" 팝업 ----
// 런처가 새 버전으로 바뀐 뒤 처음 켰을 때 딱 한 번, 그 버전의 패치노트를 팝업으로 보여 준다.
// 마지막으로 보여 준 버전은 설정(lastSeenVersion)에 기억한다. 패치노트를 못 가져왔으면 기록하지 않고 다음에 다시 해 본다. (규칙은 whatsnew.ts)
const whatsNewDialog = $('whatsnew-dialog');

function openWhatsNew(entry: Json, version: string) {
  $('whatsnew-title').textContent = `런처 ${version}`;
  $('whatsnew-date').textContent = entry.date ? patchDate(entry.date, true) : '';
  const notes = cleanWhatsNewNotes(entry.notes, version);
  $('whatsnew-notes').replaceChildren(...(notes.length > 0 ? notes : ['바뀐 내용이 따로 적혀 있지 않아요.']).map((note) => makeEl('li', '', note)));
  whatsNewDialog.showModal();
  refreshNavButtons();
}

async function checkWhatsNew(settings: Json) {
  const current = normalizeVersion(settingsMeta ? settingsMeta.info.launcherVersion : '');
  let result;
  try {
    result = await window.launcher.getPatchNotes('launcher');
  } catch {
    result = { ok: false, entries: [] };
  }
  // 그 사이 게임을 받고 있거나 다른 창이 떠 있으면 방해하지 않는다 (기록하지 않았으니 다음에 다시 보여 준다)
  const decision = decideWhatsNew({ lastSeen: settings.lastSeenVersion, current, result });
  if (decision.action === 'mark') saveSettings({ lastSeenVersion: current });
  if (decision.action !== 'show' || play.running || topDialog()) return;
  saveSettings({ lastSeenVersion: current }); // 보여 주는 순간 기록해서, 어떻게 닫아도 한 번만 뜬다
  openWhatsNew(decision.entry, current);
}

$('whatsnew-ok').addEventListener('click', () => closeDialog(whatsNewDialog));
$('whatsnew-all').addEventListener('click', async () => {
  await closeDialog(whatsNewDialog);
  showPage('patchnotes');
  window.dispatchEvent(new CustomEvent('mylauncher:patch-tab', { detail: 'launcher' })); // 런처 탭으로 (React 패치노트 화면이 듣는다)
});
whatsNewDialog.addEventListener('click', (event: Event) => {
  if (event.target === whatsNewDialog) closeDialog(whatsNewDialog);
});

// ---- 시작할 때 한 번 (src/legacy/index.ts가 모든 파일을 불러온 뒤에 부른다) ----
export function startPlay() {
  showPage('home');
  refreshAccount();
  // 설정(메모리, Minecraft 버전)을 미리 읽어 플레이 바에 보이게 하고, 모드 목록으로 새 버전 여부를 확인한다.
  window.launcher
    .getSettings()
    .then((data) => {
      play.playAfterUpdate = data.settings.playAfterUpdate;
      play.backupWorlds = data.settings.backupWorlds;
      play.backupNoticeSeen = data.settings.backupNoticeSeen;
      applyInstanceInfo(data); // 고른 인스턴스에 맞춰 홈을 맞춘다 (버전 줄·서버 상태·메모리·모드팩 새 버전)
      // 홈이 다 나타난 뒤(약 1.5초 뒤)에 팝업을 띄운다
      setTimeout(() => checkWhatsNew(data.settings), 1500);
    })
    .catch(() => {});
  loadModList(false);
  refreshInstalled();
  renderPlay();
}

// ---- 런처 업데이트 (설정 > 업데이트) ----
// 메인 프로세스가 알려 주는 상태(status)에 맞춰 글자와 버튼을 바꾼다.
function renderUpdate(state: Json) {
  const button = $('update-check');
  const title = $('update-title');
  const detail = $('update-detail');
  detail.textContent = '';
  button.disabled = false;
  button.dataset.mode = 'check';
  button.textContent = '업데이트 확인';
  button.classList.remove('spinning');
  switch (state.status) {
    case 'dev':
      title.textContent = '설치한 런처에서만 업데이트할 수 있어요';
      button.disabled = true;
      break;
    case 'checking':
      title.textContent = '새 버전을 확인하는 중...';
      button.disabled = true;
      button.replaceChildren(iconEl(''), ' 확인하는 중');
      button.classList.add('spinning');
      break;
    case 'none':
      title.textContent = '최신 버전이에요';
      break;
    case 'downloading':
      title.textContent = `새 버전 ${state.version} 받는 중... ${state.percent}%`;
      button.disabled = true;
      break;
    case 'ready':
      title.textContent = `새 버전 ${state.version} 준비가 끝났어요`;
      detail.textContent = '다시 시작하면 바로 설치돼요.';
      button.dataset.mode = 'install';
      button.textContent = '다시 시작하고 설치';
      break;
    case 'error':
      title.textContent = '업데이트를 확인하지 못했어요';
      detail.textContent = state.error;
      break;
    default:
      title.textContent = '업데이트를 확인해 보세요';
  }
  // 설치 준비가 끝났으면 사이드바 설정 버튼에 점을 보여 알려 준다 (모드 새 버전 점과 같이 쓴다).
  launcherUpdateReady = state.status === 'ready';
  updateNavDot();
  lastUpdateState = state;
  renderHomeUpdate();
}

// 게임을 받거나 하는 중에 설치하면 런처가 꺼지면서 게임도 멈출 수 있어서, 그동안은 설치를 막는다.
function installBlockedReason() {
  if (!play.running) return '';
  return play.phase === 'playing' ? '게임을 끄면 설치할 수 있어요' : '게임 받기가 끝나면 설치할 수 있어요';
}

// 홈 왼쪽 위의 런처 업데이트 알약: 받는 중(진행률) / 준비 완료(설치 버튼)일 때만 보인다. 최신·확인 실패면 숨긴다.
function renderHomeUpdate() {
  const state = lastUpdateState;
  const pill = $('update-pill');
  const downloading = state.status === 'downloading';
  const ready = state.status === 'ready';
  pill.hidden = !downloading && !ready;
  if (pill.hidden) return;
  const version = state.version && state.version !== 'null' ? `${state.version} ` : '';
  const blocked = ready ? installBlockedReason() : '';
  pill.classList.toggle('ready', ready);
  $('update-pill-icon').textContent = ready ? '' : ''; // 준비 완료: 업데이트 모양, 받는 중: 내려받기 모양
  $('update-pill-text').textContent = ready ? `새 런처 ${version}준비 완료` : `새 런처 ${version}받는 중 ${state.percent || 0}%`;
  $('update-pill-bar').hidden = !downloading;
  $('update-pill-fill').style.transform = `scaleX(${(state.percent || 0) / 100})`;
  $('update-pill-install').hidden = !ready || Boolean(blocked);
  $('update-pill-note').hidden = !blocked;
  $('update-pill-note').textContent = blocked;
  // 설정 > 업데이트의 설치 버튼도 같은 이유로 막는다
  if (ready) {
    $('update-check').disabled = Boolean(blocked);
    $('update-detail').textContent = blocked || '다시 시작하면 바로 설치돼요.';
  }
}

$('update-pill-install').addEventListener('click', () => {
  if (lastUpdateState.status === 'ready' && !installBlockedReason()) window.launcher.installUpdate();
});
$('update-check').addEventListener('click', () => {
  if ($('update-check').dataset.mode === 'install') {
    if (!installBlockedReason()) window.launcher.installUpdate();
  } else window.launcher.checkUpdate();
});
window.launcher.onUpdateState(renderUpdate);
window.launcher
  .getUpdateState()
  .then(renderUpdate)
  .catch(() => {});
