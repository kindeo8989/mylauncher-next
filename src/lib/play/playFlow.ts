import type { Found } from '../../pages/find/useFindSearch';
import { refreshAccount, doLogin, getAccount, subscribeAccount } from '../accountStore';
import { addLog } from '../logStore';
import { invoke } from '../tauri';
import { launchTargetChanged } from './launchTarget';
import { getGameRuns, startGameRuns, subscribeGameRuns } from './gameRuns';
import { showToast } from '../toast';

import { explainStartError } from './startError';
import { publishPlayView, registerPlayActions } from './playStore';
import { checkUpdates } from '../updateStore';
import { hasServer } from '../instances/instancesStore';
import { backupRequests, conflictRequests, dedupOfferRequests, firstRamRequests, memoryRequests, secondLaunchRequests, whatsNewRequests, type FirstRamAdvice, type ModProblem } from './playDialogs';
import type { ModListResult } from '../mods/modTypes';
import { loadModList, onModResult, setDownloadState } from '../mods/modsStore';
import { formatSize, patchDate } from '../format';
import { refreshServerStatus } from '../statusStores';
import { refreshNotices } from '../news/newsStore';
import { topDialog } from '../ui';
import { getInstalledModpack, setInstalledModpack } from '../settings/launcherInfo';
import { getSettingsData, setSettingsData, getSettings, subscribeSettings, saveSettings, type Settings, type SettingsData } from '../settings/settingsStore';
import { formatRam } from '../format';
import { normalizeVersion, decideWhatsNew, cleanWhatsNewNotes } from '../news/whatsnew';
import { setStartFilter } from '../searchJump';

// 화면 이동은 React(App.tsx)가 맡는다
const showPage = (name: string) => window.__reactNav.showPage(name);

// ---- 홈: 하단 플레이 바 ----
// 플레이 버튼 하나가 상황에 맞게 바뀐다: 로그인 필요 / 새 버전 있음 / 최신 / 준비·받는 중 / 실행 중.
interface PlayState {
  account: string | null;
  running: boolean;
  mode: string;
  phase: string;
  progress: number | null;
  speed: string | null;
  stage: string | null;
  installed: boolean | null;
  cancelling: boolean;
  update: 'pending' | 'ok' | 'new' | 'failed';
  error: boolean;
  errorText: string;
  maxRam: number;
  backupWorlds: boolean;
  backupNoticeSeen: boolean;
  serverVersion: string | null;
  packUpdate: string | null;
  getCount: number; // 받을 서버 모드 개수 (updateFromModList가 채운다)
  getBytes: number; // 그 크기(바이트)
  others: number; // 다른 인스턴스에서 켜진 게임 수 (applyRuns가 채운다)
  otherNames: string;
  allowMulti: boolean; // 설정의 "다른 인스턴스의 게임을 같이 켜기"
}
export const play: PlayState = {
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
  backupWorlds: false, // 설정의 "모드팩 업데이트 전에 월드 백업"
  backupNoticeSeen: false, // 첫 업데이트 전 백업 안내를 이미 봤는지
  serverVersion: null, // 서버 모드 목록의 모드팩 버전
  packUpdate: null, // 고른 인스턴스의 모드팩(Modrinth·CurseForge·FTB)에 새 버전이 있으면 그 버전 이름
  getCount: 0,
  getBytes: 0,
  others: 0,
  otherNames: '',
  allowMulti: false,
};

// 설정이 바뀌면 홈의 플레이 바도 맞춘다: 메모리 표시, 업데이트 버튼이 하는 일, 첫 업데이트 전 백업 안내를 띄울지
let lastSettings = getSettings();
subscribeSettings(() => {
  settingsMeta = getSettingsData();
  const s = getSettings();
  if (!s || s === lastSettings) return;
  lastSettings = s;
  play.maxRam = s.maxRam;
  play.backupWorlds = s.backupWorlds;
  play.backupNoticeSeen = s.backupNoticeSeen;
  applyRuns();
});

// 지금 고른 인스턴스가 서버 모드 목록으로 관리되는 기본 인스턴스인지 (정보를 아직 못 읽었으면 그렇다고 본다)
function isManagedInstance() {
  return !settingsMeta || settingsMeta.info.managed !== false;
}

// 설정 화면이 받아 둔 설정 정보 (설정 저장소가 바뀔 때마다 따라간다)
let settingsMeta: SettingsData | null = getSettingsData();

// 고른 인스턴스에 맞춰 홈 화면을 맞춘다: 버전 줄, 서버 상태 알약, 메모리, 모드팩 새 버전 확인.
export async function applyInstanceInfo(data: SettingsData) {
  setSettingsData(data);
  const info = data.info;
  window.dispatchEvent(new Event('mylauncher:instance')); // 인스턴스 목록(lib/instances/instancesStore)이 고른 것을 다시 읽는다
  play.maxRam = info.maxRam || data.settings.maxRam;
  play.packUpdate = null;
  renderPlay();
  if (!info.pack) return;
  try {
    const r = await window.launcher.checkPackUpdate(info.instanceId);
    // 확인하는 사이에 다른 인스턴스로 바꿨으면 버린다
    if (settingsMeta === data && r && r.ok && r.hasUpdate) play.packUpdate = (r.latest && (r.latest.number || r.latest.name)) || '새 버전';
  } catch {
    // 확인하지 못해도 플레이는 그대로 할 수 있다
  }
  renderPlay();
}

// 단계별 안내 줄 (받는 중 플레이 바의 둘째 줄)
const STAGE_HINT = {
  'Java 받는 중': 'Mojang 서버에서 받아요 · 처음 한 번만, 약 50~100MB',
  '게임 파일 받는 중': '마인크래프트 본체 · 처음에는 수백 MB라 몇 분 걸려요',
  '모드 로더 설치 중': '모드 로더(Forge·Fabric 등)를 설치해요 · 몇 분 걸릴 수 있어요',
  '모드팩 받는 중': '모드팩의 모드와 설정을 받아요',
  '가져오면서 게임 받는 중': '다른 런처의 파일을 복사하면서 게임도 받아요 · 원래 파일은 그대로 둬요',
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
async function refreshInstalled() {
  try {
    play.installed = await window.launcher.isGameInstalled();
  } catch {
    play.installed = null;
  }
  renderPlay();
}

// 모드 목록 결과로 "새 버전 있음"을 판단한다: 필수 모드가 최신이 아니거나, 켜 둔 선택 모드를 아직 못 받았을 때.
function updateFromModList(result: ModListResult) {
  if (!result.ok) play.update = 'failed';
  else {
    // 패치노트의 "내 버전" 표시도 같은 결과로 맞춘다
    setInstalledModpack(result.installedVersion || null);
    play.serverVersion = result.version || null; // 플레이 바의 "모드팩 내 버전 · 새 버전 사용 가능" 줄에 쓴다
    const requiredChanged = result.required.some((mod) => mod.status !== 'installed');
    const optionalToGet = result.optional.some((mod) => mod.pending === 'download');
    const packsToGet = (result.optionalPacks || []).some((p) => p.pending === 'download');
    play.update = requiredChanged || optionalToGet || packsToGet ? 'new' : 'ok';
    // 받을 서버 모드 개수와 크기: 홈 버튼·안내 줄에 보여 준다 (모드 화면의 '받을 모드 N개 · 크기'와 같은 계산)
    const toGet = [
      ...result.required.filter((mod) => mod.status !== 'installed'),
      ...result.optional.filter((mod) => mod.pending === 'download'),
      ...(result.optionalPacks || []).filter((p) => p.pending === 'download'),
    ];
    play.getCount = toGet.length;
    play.getBytes = toGet.reduce((sum, mod) => sum + (mod.size || 0), 0);
  }
  renderPlay();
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
  let sub = mine || latest ? `서버 모드 ${hasNewer ? mine : mine || latest}` : info;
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
  } else if (play.others > 0 && !play.allowMulti) {
    // 다른 인스턴스의 게임이 켜져 있고 같이 켜기를 꺼 두었다
    mark = 'running';
    title = `${play.otherNames} 실행 중`;
    sub = '같이 켜려면 설정 › 게임에서 "게임 여러 개 같이 켜기"를 켜요';
    label = '다른 게임 실행 중';
    busy = true;
    playing = true; // 받는 중이 아니라서 받기 목록(TasksButton)에 넣지 않는다
  } else if (!loggedIn && needsDownload()) {
    // 차례대로: 먼저 로그인 → 받기 → 플레이. 큰 버튼은 늘 지금 할 일 하나만 말한다.
    // (로그인 없이 먼저 받고 싶으면 플레이 메뉴의 '로그인 없이 먼저 받기')
    mark = 'login';
    title = '먼저 Microsoft 계정으로 로그인해요';
    sub = managed && play.getCount ? `로그인하면 게임 본체와 서버 모드 ${play.getCount}개 · ${formatSize(play.getBytes)}를 받아요` : '로그인하면 게임 본체를 받아요 · 처음 한 번만';
    label = 'Microsoft로 로그인';
    icon = '';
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
    label = fresh ? '받고 플레이' : '업데이트 후 플레이';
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

  // 아직 게임 파일이 없는 인스턴스
  if (loggedIn && label === '플레이' && play.installed === false) {
    label = '받고 플레이';
    icon = '\uE896';
  }
  // 다른 인스턴스의 게임이 켜져 있으면 "같이 켜기" (받기만·검사는 그 게임이 끝난 뒤에)
  if (!play.running && play.others > 0 && play.allowMulti && loggedIn && (label === '플레이' || label === '받고 플레이')) {
    label = '같이 켜기';
    if (sub === packSub) sub = `${play.otherNames} 실행 중 · ${sub}`;
  }

  if (sub !== packSub) subAccent = ''; // 다른 상태(실행 중, 받는 중 등)의 문구에는 금색 부분을 붙이지 않는다

  // 보여 줄 모양을 React 플레이 바(components/PlayBar.tsx)로 보낸다
  publishPlayView({
    mark,
    title,
    sub,
    subAccent,
    label,
    icon,
    busy,
    playing,
    progress,
    cancellable,
    cancelling: Boolean(play.cancelling),
    errorLink: Boolean(play.error && !play.running),
    mainDisabled: busy || getAccount().loginRunning,
    running: Boolean(play.running),
    phase: String(play.phase ?? ''),
    update: String(play.update ?? ''),
    packUpdate: play.packUpdate ?? null,
    step: !loggedIn ? 'login' : needsDownload() || (managed && play.update === 'new') ? 'download' : 'play',
    fresh: needsDownload(),
    prefetch: !loggedIn && needsDownload() && !play.running,
    getOnly: loggedIn && !play.running && !play.others && (needsDownload() || (managed && play.update === 'new')),
    gamesRunning: getGameRuns().games.length,
  });
  // 모드 화면의 알약도 받는 중·진행률을 따라간다
  setDownloadState({ running: Boolean(play.running), phase: String(play.phase ?? ''), stage: String(play.stage ?? ''), progress: play.progress ?? null });
}

// mode: 'play'(다 받고 게임 실행) / 'update'(업데이트만 하기) / 'verify'(무결성 검사: 파일을 다 확인하고 게임은 켜지 않음)
let memoryChecking = false; // 메모리 안내를 확인하는 동안 플레이를 또 누르지 않게
let launchId = ''; // 플레이를 누른 순간의 인스턴스 id. 검사·안내 창을 거쳐 game_start까지 들고 간다.
const currentInstanceId = () => String(settingsMeta?.info.instanceId ?? '');
export async function startGame(mode: string) {
  if (play.running || memoryChecking) return;
  launchId = currentInstanceId();
  // 게임 실행은 로그인해야 한다 (메인 프로세스도 한 번 더 막는다). 업데이트만 하기는 게임을 켜지 않아서 로그인 없이도 된다.
  if (mode === 'play' && !play.account) return;
  // 모드팩 버전이 바뀌는 첫 업데이트인데 월드 백업이 꺼져 있으면, 시작하기 전에 한 번만 알려 준다. (처음 설치는 월드가 없어서 안 띄운다.)
  if (mode !== 'verify' && needsBackupNotice()) {
    backupRequests.open({ mode, from: String(getInstalledModpack()), to: String(play.serverVersion) });
    return;
  }
  // 게임을 켤 때만: 최대 메모리가 모드팩 권장값보다 작으면 먼저 물어본다
  if (mode === 'play') {
    memoryChecking = true;
    // 모드팩을 받고 처음 플레이하면 메모리를 꼭 한 번 정하게 한다 (받기 전에 띄운다)
    try {
      const first = await invoke<FirstRamAdvice | null>('settings_first_ram');
      if (first) {
        memoryChecking = false;
        firstRamRequests.open(first);
        return;
      }
    } catch {
      // 확인하지 못해도 게임 시작은 막지 않는다
    }
    let advice = null;
    try {
      advice = await window.launcher.getMemoryAdvice();
    } catch {
      advice = null; // 확인하지 못해도 게임 시작은 막지 않는다
    }
    memoryChecking = false;
    if (advice && memoryAdviceSkipped !== advice.recommended) {
      memoryRequests.open(advice);
      return;
    }
  }
  await continueLaunch(mode);
}

// 메모리 안내 다음 단계: 실행 전 모드 확인 → 다른 게임과 같이 켜기 확인 → 시작
async function continueLaunch(mode: string, skipModCheck = false) {
  if (mode === 'play' && !skipModCheck && !(await modsLookOk())) return;
  if (mode === 'play' && play.others > 0) {
    const go = await checkSecondLaunch();
    if (!go) return;
  }
  launchGame(mode);
}

// ---- 실행 전 모드 확인 (H) ----
// 같은 모드 두 개·빠진 필수 모드·로더나 버전이 다른 jar가 있으면 창(dialogs/ConflictDialog)으로 알린다. 막지는 않는다.
// "이 경고 다시 보지 않기"로 고른 문제는 이 PC에서 그 인스턴스에 다시 띄우지 않는다.
let modChecking = false;
export function modCheckIgnored(id: string): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(`mylauncher:modcheck-ignore:${id}`) ?? '[]') as unknown;
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}
async function modsLookOk(): Promise<boolean> {
  const id = settingsMeta?.info.instanceId as string | undefined;
  if (!id || modChecking) return !modChecking;
  modChecking = true;
  let problems: ModProblem[] = [];
  try {
    const r = await invoke<{ ok: boolean; problems?: ModProblem[] }>('mods_check_conflicts', { id });
    problems = r.ok ? (r.problems ?? []) : [];
  } catch {
    problems = []; // 확인하지 못해도 게임 시작은 막지 않는다
  } finally {
    modChecking = false;
  }
  const ignored = modCheckIgnored(id);
  const shown = problems.filter((p) => !ignored.includes(p.key));
  if (!shown.length) return true;
  conflictRequests.open({ instanceId: id, problems: shown });
  return false;
}

// 다른 게임이 켜져 있을 때: Rust가 막거나(같이 켜기 꺼짐) 알릴 것(메모리·같은 서버)을 돌려준다. 알릴 것이 있으면 확인 창(dialogs/ConfirmDialog)으로 한 번 묻는다.
interface SecondCheck {
  ok: boolean;
  error?: string;
  others?: number;
  warnings?: ({ kind: 'memory'; needMb: number; totalMb: number } | { kind: 'server'; other: string })[];
}
async function checkSecondLaunch(): Promise<boolean> {
  let r: SecondCheck;
  try {
    r = await invoke<SecondCheck>('game_check_second');
  } catch {
    return true; // 확인하지 못해도 막지 않는다 (Rust가 한 번 더 막는다)
  }
  if (!r.ok) {
    showToast(r.error ?? '지금은 같이 켤 수 없어요.', true);
    return false;
  }
  const lines = (r.warnings ?? []).map((w) =>
    w.kind === 'memory' ? `메모리가 모자라 둘 다 느려질 수 있어요 (필요 ${formatRam(w.needMb)} · PC ${formatRam(w.totalMb)})` : `'${w.other}'와 같은 계정으로 같은 서버에 들어가요. 먼저 들어간 쪽이 튕겨요`,
  );
  if (!lines.length) return true;
  secondLaunchRequests.open({ lines, onOk: () => launchGame('play') });
  return false;
}

// ---- 월드 백업 안내 ----
// 백업은 기본이 꺼져 있어서, 켜는 걸 모르는 채 모드팩이 바뀌면 월드를 되돌릴 방법이 없다. 첫 업데이트 전에 한 번만 알려 준다. 창은 src/dialogs/BackupDialog.tsx.
function needsBackupNotice() {
  const changing = Boolean(getInstalledModpack() && play.serverVersion && getInstalledModpack() !== play.serverVersion);
  return changing && play.update === 'new' && !play.backupWorlds && !play.backupNoticeSeen;
}

function launchGame(mode: string) {
  // 누른 뒤(모드 검사·안내 창) 다른 인스턴스를 골랐으면 조용히 다른 게임을 켜지 않고 멈춘다. Rust도 한 번 더 본다.
  if (launchTargetChanged(launchId, currentInstanceId())) {
    pendingWorld = null;
    launchId = '';
    showToast('플레이를 누른 뒤 다른 인스턴스를 골랐어요. 켤 인스턴스를 확인하고 다시 눌러 주세요.', true);
    return;
  }
  play.error = false;
  play.mode = mode;
  window.launcher.startGame(mode, mode === 'play' ? pendingWorld : null, launchId || null);
  pendingWorld = null;
  launchId = '';
}

// ---- 메모리 안내 ----
// "그대로 시작"을 고르면 런처를 끌 때까지 같은 권장값으로는 다시 묻지 않는다. 창은 src/dialogs/MemoryDialog.tsx.
let memoryAdviceSkipped: unknown = null;

// 플레이 바의 큰 버튼
function primaryAction(world?: string) {
  if (play.running || holds > 0 || (settingsMeta && !settingsMeta.info.instanceId)) return;
  pendingWorld = null;
  if (!play.account) doLogin(); // 차례대로: 먼저 로그인 (받기만 먼저 하려면 플레이 메뉴)
  // 받을 게 있으면 받은 뒤 바로 켠다 (받기만 하려면 플레이 메뉴의 '받기만 하기')
  else {
    pendingWorld = world ?? null;
    startGame('play');
  }
}
let pendingWorld: string | null = null; // 켜자마자 들어갈 월드 (메모리 안내 창을 거쳐도 남아 있다가 시작할 때 쓴다)
// 취소(X): 받는 중·준비 중인 게임 시작을 멈춘다. 이미 게임 창이 뜬 뒤에는 메인 프로세스가 받아들이지 않는다.
async function cancelGame() {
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
}
registerPlayActions({
  primary: () => primaryAction(),
  startGame: (mode) => startGame(mode),
  cancel: cancelGame,
  launch: (mode, opts) => void continueLaunch(mode, opts?.skipModCheck),
  skipMemoryAdvice: (recommended) => {
    memoryAdviceSkipped = recommended;
  },
  applyInstanceInfo: (data) => applyInstanceInfo(data),
  markBackupNoticeSeen: () => {
    play.backupNoticeSeen = true;
  },
});

// 설정은 창이 아니라 화면이라 닫기(X) 버튼이 없다. 왼쪽 메뉴나 Esc로 다른 화면에 간다.
// Esc: 열린 작은 메뉴나 창이 있으면 그것만 닫고, 없으면 홈이 아닌 화면(인스턴스·서버 모드·패치노트·로그·설정)에서 홈으로 돌아간다.
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape') return;
  // 열린 작은 메뉴(React)는 그 메뉴가 Esc로 닫는다. 여기서 화면까지 옮기면 안 된다
  if (document.querySelector<HTMLElement>('[aria-haspopup="menu"][aria-expanded="true"]')) return;
  // 열린 작은 창(업데이트 확인·받는 중)도 그 창만 닫는다
  if (document.querySelector<HTMLElement>('[aria-haspopup="dialog"][aria-expanded="true"]')) return;
  const field = document.activeElement;
  // 글자 입력칸에 글이 있으면 Esc는 입력칸 비우기용이라서 화면은 옮기지 않는다
  if (field instanceof HTMLInputElement && field.value !== '') return;
  if (document.querySelector<HTMLElement>('dialog[open]')) return;
  const current = [...document.querySelectorAll<HTMLElement>('.page')].find((page) => !page.hidden);
  if (!current || current.dataset.page === 'home') return;
  // 화면 안에서 먼저 돌아갈 곳(상세 → 목록, 받기 → 인스턴스, 읽기 → 소식)이 있으면 거기로
  if (!window.dispatchEvent(new CustomEvent('mylauncher:back', { detail: current.dataset.page, cancelable: true }))) return;
  showPage('home');
});

// 게임 진행 상황은 로그 줄로 온다. 받는 중 %와 "게임 프로세스 시작" 줄에서 플레이 바 상태를 읽는다.
function readPlayLog(text: string) {
  if (text.startsWith('알림: ')) return void showToast(text.slice(4)); // Rust가 화면에 잠깐 알리고 싶은 말 (예: 서버가 꺼져 있어 메인 화면으로 시작해요)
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

// 로그인 상태가 바뀌면 플레이 버튼도 맞춘다 (로그인 여부, 로그인 창이 열려 있는 동안 막기)
let lastAccount = getAccount();
subscribeAccount(() => {
  const a = getAccount();
  if (a.name === lastAccount.name && a.loginRunning === lastAccount.loginRunning) return;
  lastAccount = a;
  play.account = a.name;
  renderPlay();
});
// 모드 목록 결과가 정해질 때마다 홈의 플레이 버튼과 사이드바 점도 같은 결과로 맞춘다 (lib/mods/modsStore.ts)
onModResult((result) => updateFromModList(result));
// 모드 화면의 [모드 받기]: 홈의 [업데이트]처럼 받기만 하고 게임은 켜지 않는다 (로그인 없이도 된다)
window.addEventListener('mylauncher:start-update', () => startGame('update'));

// 게임 로그·상태 이벤트 듣기 (window.launcher는 모듈을 불러올 때는 아직 없어서 startPlay에서 붙인다)
function listenGame() {
  window.launcher.onLog((text) => {
    addLog(text);
    readPlayLog(text);
  });
  startGameRuns();
  subscribeGameRuns(applyRuns);
}

// 켜진 게임 목록(lib/play/gameRuns)을 플레이 바에 맞춘다. 플레이 바는 고른 인스턴스 기준:
// running = 받기·준비 중이거나 고른 인스턴스의 게임이 켜져 있음. 다른 인스턴스의 게임은 others로 센다.
let lastGames = 0;
function applyRuns() {
  const r = getGameRuns();
  const sel = settingsMeta?.info.instanceId ?? '';
  const mine = r.games.some((g) => g.id === sel);
  const running = r.prep || mine;
  const others = r.games.filter((g) => g.id !== sel);
  play.others = others.length;
  play.otherNames = others.length === 1 ? `'${others[0].name}'` : `게임 ${others.length}개`;
  play.allowMulti = r.allowMulti;
  document.documentElement.classList.toggle('game-running', r.prep || r.games.length > 0); // 게임 중에는 홈 배경 움직임을 멈춘다 (hero-slideshow.ts, home.css)
  const ended = r.games.length < lastGames;
  lastGames = r.games.length;
  if (running !== Boolean(play.running)) {
    play.running = running;
    play.phase = 'prep';
    play.progress = null;
    play.speed = null;
    play.stage = null;
    play.cancelling = false;
    // 받기·게임이 끝났으면 모드 상태가 바뀌었을 수 있으니 서버 목록을 새로 확인한다.
    if (!running) {
      refreshInstalled(); // 방금 게임을 받았을 수 있으니 버튼 글자를 다시 정한다
      loadModList(true).finally(() => checkUpdates());
    }
  }
  // 고른 인스턴스의 게임이 켜져 있고 그 인스턴스를 준비하는 중이 아니면 "실행 중"
  if (mine && r.prepId !== sel) play.phase = 'playing';
  if (ended) window.dispatchEvent(new Event('mylauncher:game-ended')); // 홈 배경(최근 스크린샷)을 다시 읽는다
  renderPlay();
}

// ---- 런처 업데이트 뒤 "바뀐 점" 팝업 ----
// 런처가 새 버전으로 바뀐 뒤 처음 켰을 때 딱 한 번, 그 버전의 패치노트를 팝업으로 보여 준다.
// 마지막으로 보여 준 버전은 설정(lastSeenVersion)에 기억한다. 패치노트를 못 가져왔으면 기록하지 않고 다음에 다시 해 본다. (규칙은 whatsnew.ts)
// 처음 켤 때 설정 화면(SetupWizard)이 떠 있으면 팝업을 미뤘다가, 설정을 끝낸 뒤 띄운다 (App.tsx가 알려 준다).
let setupShowing = false;
let whatsNewWaiting: Settings | null = null;
let newUser = false; // 처음 쓰는 사람: 업데이트한 것이 아니니 "바뀐 점"을 띄우지 않는다
export function setSetupShowing(showing: boolean, full = false) {
  setupShowing = showing;
  if (full) newUser = true;
  if (!showing && whatsNewWaiting) {
    const s = whatsNewWaiting;
    whatsNewWaiting = null;
    setTimeout(() => checkWhatsNew(s), 600);
  }
}

async function checkWhatsNew(settings: Settings) {
  if (setupShowing) {
    whatsNewWaiting = settings;
    return;
  }
  const current = normalizeVersion(settingsMeta ? settingsMeta.info.launcherVersion : '');
  if (newUser) {
    saveSettings({ lastSeenVersion: current, dedupOffered: true });
    return;
  }
  let result;
  try {
    result = await window.launcher.getPatchNotes('launcher');
  } catch {
    result = { ok: false, entries: [] };
  }
  // 그 사이 게임을 받고 있거나 다른 창이 떠 있으면 방해하지 않는다 (기록하지 않았으니 다음에 다시 보여 준다)
  const decision = decideWhatsNew({ lastSeen: settings.lastSeenVersion, current, result });
  if (decision.action === 'mark') saveSettings({ lastSeenVersion: current });
  if (decision.action === 'show' && decision.entry && !play.running && !topDialog()) {
    saveSettings({ lastSeenVersion: current }); // 보여 주는 순간 기록해서, 어떻게 닫아도 한 번만 뜬다
    whatsNewRequests.open({
      version: current,
      date: typeof decision.entry.date === 'string' && decision.entry.date ? patchDate(decision.entry.date, true) : '',
      notes: cleanWhatsNewNotes(decision.entry.notes, current),
    });
  }
  void offerDedup(settings);
}

// ---- 런처 업데이트 뒤 한 번: 같은 파일 합치기 권하기 (dialogs/DedupOfferDialog) ----
// 예전부터 쓰던 사람만(처음 쓰는 사람은 위에서 dedupOffered를 켠다). "바뀐 점" 창이 닫힌 뒤 찾아보고,
// 아낄 수 있는 용량이 DEDUP_OFFER_MIN 이상일 때만 띄운다. 띄우거나 아낄 게 적으면 기록해서 다시 묻지 않는다.
// 게임이 켜져 있거나 다른 창이 떠 있으면 기록하지 않고 다음에 런처를 켤 때 다시 해 본다.
const DEDUP_OFFER_MIN = 100 * 1024 * 1024;
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
let dedupOfferStarted = false;
async function offerDedup(settings: Settings) {
  if (settings.dedupOffered || dedupOfferStarted) return;
  dedupOfferStarted = true;
  await wait(1500);
  for (let i = 0; i < 600 && topDialog(); i++) await wait(1000); // "바뀐 점" 창을 닫을 때까지 (최대 10분)
  const busy = () => Boolean(topDialog() || play.running || play.others > 0);
  if (busy()) return;
  const r = await invoke<{ ok: boolean; bytes?: number; files?: number }>('dedup_scan').catch(() => null);
  if (!r?.ok || busy()) return;
  saveSettings({ dedupOffered: true });
  if ((r.bytes ?? 0) < DEDUP_OFFER_MIN) return;
  dedupOfferRequests.open({ bytes: r.bytes ?? 0, files: r.files ?? 0 });
}

// ---- 시작할 때 한 번 (App.tsx가 화면을 그린 뒤 한 번 부른다) ----
let started = false;
export function startPlay() {
  if (started) return; // 개발 중 효과가 두 번 불려도 한 번만 한다
  started = true;
  listenGame();
  showPage('home');
  refreshAccount();
  // 설정(메모리, Minecraft 버전)을 미리 읽어 플레이 바에 보이게 하고, 모드 목록으로 새 버전 여부를 확인한다.
  window.launcher
    .getSettings()
    .then((data) => {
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

// ---- 홈 새로고침과 인스턴스 (App.tsx·React 화면들이 부른다) ----
// 홈의 선반·인스턴스 목록의 "바로 플레이": 그 인스턴스를 고르고 (보던 화면은 그대로) 플레이 버튼을 누른 것처럼 한다.
// 로그인·받기·메모리 안내는 플레이 버튼이 그대로 맡는다. 바꾸지 못하면(게임이 켜져 있는 등) 이유를 돌려준다.
// world를 주면 게임이 켜지자마자 그 월드로 들어간다 (마인크래프트 1.20+, Rust가 월드 이름을 다시 검사한다).
export async function playInstance(id: string, world?: string): Promise<string | null> {
  const err = await selectInstance(id);
  if (err) return err;
  primaryAction(world);
  return null;
}

// 인스턴스를 고르기만 한다 (화면은 그대로). 실패하면 이유를 돌려준다.
let selecting: Promise<unknown> = Promise.resolve();
let holds = 0; // 고르는 중이면 0보다 크다. 그동안은 플레이를 막는다 (옛 인스턴스가 켜지지 않게)
let selectSeq = 0;
export function selectInstance(id: string): Promise<string | null> {
  holds++;
  const mine = ++selectSeq;
  // 줄에 서 있는 동안 더 새로운 요청이 오면 이 요청은 건너뛴다 (빠르게 여러 개를 눌러도 마지막 것만 실제로 고른다)
  const job = selecting.then(() => (mine === selectSeq ? doSelect(id) : null)).finally(() => holds--);
  selecting = job.catch(() => {});
  return job;
}
async function doSelect(id: string): Promise<string | null> {
  if (settingsMeta?.info.instanceId === id) return null;
  if (getGameRuns().prep) return '받거나 준비하는 중이에요. 끝난 뒤 바꿀 수 있어요.';
  let r: { ok: boolean; error?: string };
  try {
    r = await invoke<{ ok: boolean; error?: string }>('instance_select', { id });
  } catch (e) {
    return String(e);
  }
  if (!r.ok) return r.error ?? '인스턴스를 바꾸지 못했어요.';
  await instanceChanged(false);
  return null;
}
// RPG 서버 추가 (빈 홈의 추천 카드·새 인스턴스 창). 실패하면 이유를 돌려준다.
export async function addServer(): Promise<string | null> {
  let r: { ok: boolean; error?: string };
  try {
    r = await invoke<{ ok: boolean; error?: string }>('instance_add_server');
  } catch (e) {
    return String(e);
  }
  if (!r.ok) return r.error ?? '추가하지 못했어요.';
  await instanceChanged();
  return null;
}

// 홈에서 화살표로 빠르게 넘기는 동안(아직 고르기 전) 플레이를 막는다
export function holdPlay(on: boolean) {
  holds += on ? 1 : -1;
}

// 그 인스턴스를 고르고 인스턴스 화면(개요)을 연다. 실패해도(게임 중) 화면은 열어서 볼 수 있게 한다.
export async function openInstance(id: string): Promise<string | null> {
  return openInstanceManage(id, 'overview');
}

// 찾기 화면을 열고 종류(모드팩·모드·리소스 팩·셰이더 팩)와 넣을 인스턴스를 맞춘다 (FindPage가 mylauncher:find를 받는다)
export interface FindTarget {
  kind: 'modpacks' | 'mods' | 'resourcepacks' | 'shaderpacks';
  id?: string;
  query?: string; // 찾을 글자를 채워서 연다 (빠른 찾기)
}
export function openFind(target: FindTarget) {
  // 모드·리소스 팩·셰이더 팩은 그 인스턴스의 콘텐츠 칸을 "받기"로 연다 (설치됨 ↔ 받기를 같은 화면에서)
  if (target.kind !== 'modpacks') {
    const id = target.id ?? (settingsMeta?.info.instanceId as string | undefined);
    if (id) {
      if (target.query) setStartFilter(`${id}:${target.kind}:market`, target.query);
      return void openInstanceManage(id, `${target.kind}:market`);
    }
  }
  showPage('find');
  setTimeout(() => window.dispatchEvent(new CustomEvent<FindTarget>('mylauncher:find', { detail: target })), 0);
}

// 모드팩 설치를 시작했다: 인스턴스 화면으로 가서 설치하는 모습을 보여 준다 (InstancesPage·packTaskStore가 mylauncher:pack-started를 받는다)
export interface PackStarted {
  title: string;
  icon: string | null;
}
export function packStarted(title: string, icon: string | null) {
  window.dispatchEvent(new CustomEvent<PackStarted>('mylauncher:pack-started', { detail: { title, icon } }));
  showPage('instances');
}

// 공유 코드로 모드팩을 설치하는 창을 연다 (dialogs/ShareCodeDialog)
export function openShareInstall() {
  window.dispatchEvent(new Event('mylauncher:share-install'));
}

// 서버 모드 폴더를 서버 기준으로 되돌리는 창을 연다 (dialogs/RestoreDialog)
export function openRestoreServer() {
  window.dispatchEvent(new Event('mylauncher:restore-server'));
}

// 다른 런처(CurseForge 앱·Modrinth 앱·프리즘)에서 가져오기 창을 연다 (dialogs/ImportDialog)
export function openImportLocal() {
  window.dispatchEvent(new Event('mylauncher:import-local'));
}

// 고른 인스턴스의 로그 칸을 연다 (launcher: 받기가 실패했을 때처럼 런처 기록부터). 인스턴스가 없으면 로그 화면
export function openLogs(launcher = false) {
  const id = settingsMeta?.info.instanceId as string | undefined;
  if (id) void openInstanceManage(id, launcher ? 'logs:launcher' : 'logs');
  else showPage('log');
}

// 모드팩 찾기 화면의 상세를 바로 연다 (인스턴스 개요의 [보기]). FindPage가 mylauncher:find-pack을 받는다.
export function openPackDetail(hit: Found) {
  showPage('find');
  setTimeout(() => window.dispatchEvent(new CustomEvent<Found>('mylauncher:find-pack', { detail: hit })), 0);
}

// 인스턴스 화면으로 돌아간다 (개요의 [보기]로 연 모드팩 상세에서 뒤로 갈 때). 화면은 숨겨져도 남아 있어 보던 인스턴스·칸 그대로다.
export function backToInstances() {
  showPage('instances');
}

// 새 인스턴스: 인스턴스 화면을 열고 새 인스턴스 창(직접 만들기 / 모드팩 찾기 / 파일 불러오기)을 띄워 달라고 알린다.
export type NewInstanceKind = 'create' | 'import' | 'list';
export function openNewInstance(kind: NewInstanceKind) {
  showPage('instances');
  setTimeout(() => window.dispatchEvent(new CustomEvent<NewInstanceKind>('mylauncher:new-instance', { detail: kind })), 0);
}

// 어느 화면에서든 인스턴스 화면의 칸을 연다: 그 인스턴스를 고르고 칸을 바꾼다 (InstancesPage가 mylauncher:inst-tab을 받는다). 'mods:market'·'settings:memory'처럼 안쪽 칸도 적을 수 있다.
// 실패하면(게임이 켜져 있는 등) 이유를 돌려준다.
export async function openInstanceManage(id: string, tab: string): Promise<string | null> {
  showPage('instances');
  // 게임 중이라 고르지 못해도 그 인스턴스의 화면은 보여 준다 (플레이만 막힌다)
  window.dispatchEvent(new CustomEvent<{ id: string; tab: string }>('mylauncher:inst-tab', { detail: { id, tab } }));
  const err = await selectInstance(id);
  return err && !play.running ? err : null;
}

// 새로고침(F5): 홈이면 서버 상태·소식·런처 업데이트를 다시 확인한다.
export async function refreshHome() {
  await Promise.all([hasServer() ? refreshServerStatus(true) : null, refreshNotices(false, true), window.launcher.checkUpdate().catch(() => {})]);
}

// 고른 인스턴스가 바뀌었다: 홈의 버전 줄·설치 여부·모드 목록을 새 인스턴스 기준으로 다시 읽는다.
// announce=false면 목록 다시 읽기는 부르는 쪽이 한다 (고르기만 했을 때)
export async function instanceChanged(announce = true) {
  if (announce) window.dispatchEvent(new Event('mylauncher:instances'));
  try {
    applyInstanceInfo(await window.launcher.getSettings()); // 모드팩 새 버전 확인은 뒤에서 이어진다
  } catch {
    // 못 읽으면 예전 글자를 그대로 둔다
  }
  // 패치노트(모드팩 탭)와 셰이더 정보는 인스턴스마다 다르다 (React 화면들이 이 알림을 듣고 옛 정보를 버린다)
  window.dispatchEvent(new Event('mylauncher:instance-changed'));
  await refreshInstalled();
  loadModList(true); // 인터넷이 느려도 고르기는 기다리지 않는다
  if (isManagedInstance()) refreshServerStatus(true); // 서버 인스턴스로 돌아왔으면 서버 상태를 바로 다시 확인
  applyRuns(); // 고른 인스턴스가 바뀌면 "실행 중"·"같이 켜기"도 바뀐다
}

