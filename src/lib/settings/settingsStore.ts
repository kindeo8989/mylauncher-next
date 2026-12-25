// 런처 설정을 모아 두는 곳. 설정 화면(React)과 옛 화면 코드(src/lib/play/playFlow.ts 등)가 같이 쓴다.
// 저장은 saveSettings 한 곳으로만 한다: 메인 프로세스가 값을 검사해 돌려주면 그 값으로 화면을 다시 채운다.
import { dropToasts, showToast } from '../toast';
import type { LookTimes } from './lookTime';

export interface Settings {
  closeOnLaunch: boolean;
  hideToTray: boolean;
  closeToTray: boolean;
  minimizeOnLaunch: boolean; // 게임을 켜면 런처 창을 작업 표시줄로 내림 (닫기·트레이로 숨기기와 같이 켜지 않는다)
  // 게임 시작 전·후 명령, Java 앞에 붙일 명령, 게임 환경 변수 ("이름=값"을 한 줄에 하나). Rust game/play/hooks.rs와 같은 규칙
  preLaunchCmd: string;
  postExitCmd: string;
  wrapperCmd: string;
  envVars: string;
  backupKeep: number; // 월드 백업 보관 개수: 2·3·5·10, 0이면 모두 남김 (Rust game/config/settings.rs의 BACKUP_KEEP_CHOICES)
  fullScreen: boolean;
  width: number;
  height: number;
  autoConnect: boolean;
  autoConnectOnlyOnline: boolean; // 서버가 켜져 있을 때만 바로 접속
  syncGameLanguage: boolean; // 게임을 켤 때 게임 언어를 런처 언어에 맞춤
  multiGame: boolean; // 다른 인스턴스의 게임을 같이 켜기 (Rust game/session.rs game_start)
  dedupNew: boolean; // 새로 받는 모드·팩도 같은 파일이 있으면 받지 않고 합치기 (Rust game/setup/dedup.rs)
  e4mcAgreed: boolean; // 친구와 같이 하기(e4mc 중계 서버)에 동의함 (Rust mods/e4mc.rs)
  modCheck: boolean; // 실행 전 모드 확인 (Rust mods/check/conflicts.rs). 인스턴스마다 바꿀 수 있다
  timeMachine: boolean; // 모드·팩·버전을 바꾸기 전에 타임머신 기록 남기기 (Rust game/safety/timemachine.rs)
  gpuHighPerf: boolean; // 노트북에서 게임을 고성능(외장) 그래픽으로 켜기 (Rust game/play/gpu.rs)
  // 새 인스턴스를 처음 켤 때 options.txt에 넣을 기본 옵션 (기본 켜짐)
  optMusic: number; // 배경 음악 0~100
  optVolume: number; // 전체 소리 0~100
  optTutorialOff: boolean;
  optAutoJumpOff: boolean;
  optSkipMpWarning: boolean;
  optNarratorOff: boolean;
  // 새 인스턴스를 처음 켤 때 한 번 넣는 마우스·화면 값 (Rust game/options.rs first_option_lines, 게임 기본값이면 넣지 않음)
  optMouseSens: number; // 감도 0~200 (%), 기본 100
  optInvertMouse: boolean; // 마우스 반전, 기본 꺼짐
  optFov: number; // 시야각 30~110, 기본 70
  optGuiScale: number; // GUI 크기 0(자동)~4
  playAfterUpdate: boolean;
  backupWorlds: boolean;
  backupNoticeSeen: boolean;
  dedupOffered: boolean; // 런처 업데이트 뒤 같은 파일 합치기를 한 번 권했는지 (playFlow offerDedup)
  previewChannel: boolean;
  maxRam: number;
  minRam: number;
  minRamAuto: boolean;
  jvmArgs: string;
  javaPath?: string; // 예전에 고른 Java (모든 버전용)
  javaPaths?: Record<string, string>; // 버전별 Java: 칸(8·17·21·25) → 경로
  autoCheckUpdate: boolean;
  updateCheckMinutes: number; // 업데이트 확인 간격(분): 15·30·60·180, 기본 30 (Rust game/config/settings.rs와 같다)
  downloadParallel: number; // 한 번에 받는 파일 수 (0~64, 0이면 제한 없음, 기본 20. Rust game/config/settings.rs와 같다)
  proxyEnabled: boolean; // 네트워크 설정 (Rust game/config/settings.rs와 같다)
  proxyAddress: string; // "http://주소:포트" 모양으로 맞춰져 저장된다. 맞지 않는 주소는 빈 글자
  connectTimeoutSec: number; // 5~60, 기본 10
  stallTimeoutSec: number; // 10~120, 기본 30
  downloadLimitMB: number; // 0~1000 MB/s, 0이면 제한 없음
  // 홈 배경 (Rust game/config/settings.rs와 같다. 파일은 home/background.rs)
  homeBg: string; // 배경 id, 빈 글자면 기본
  homeBgDim: number; // 어둡게 0~60%
  homeBgFit: 'cover' | 'contain';
  homeBgMotion: boolean; // false면 멈춘 그림만
  homeBgSound: boolean;
  homeBgVolume: number; // 0~100
  homeBgAway: 'pause' | 'mute' | 'play'; // 다른 프로그램을 쓸 때
  homeBgBattery: boolean; // 배터리로 쓸 때 멈추기
  lookByTime: boolean; // 시간대별 분위기 켜기 (Rust game/config/settings.rs와 같다)
  lookTimes: LookTimes; // 새벽·낮·저녁·밤마다 { bg?, dim?, theme? }
  [key: string]: unknown;
}

// 설정 화면을 열 때 받아 둔 정보 (모양은 Rust 쪽 game/config/settings_cmd.rs가 정한다)
export interface SettingsData {
  settings: Settings;
  totalRam: number;
  ramStep: number;
  ramFloor: number;
  maxRamFloor: number;
  ramCeiling: number;
  recommendedRam: number;
  defaultJvmArgs: string;
  defaults?: Partial<Settings>; // 처음 값 (Rust settings::defaults). 설정 화면의 [기본값으로]가 쓴다
  info: {
    managed?: boolean; // false면 서버 인스턴스가 아니다
    launcherVersion: string;
    minecraft: string;
    forge: string;
    instance: string;
    instanceId: string; // 고른 인스턴스 id (인스턴스가 하나도 없으면 빈 글자)
    maxRam: number; // 이 인스턴스에 실제로 쓰일 최대 메모리 (인스턴스 설정이 있으면 그 값)
    server: string;
    dataFolder: string;
    pack?: { provider?: string; title?: string; version?: string } | null;
    [key: string]: unknown;
  };
}

export const BACKUP_KEEP = 2; // 월드 백업을 몇 개 남기는지의 기본값 (Rust game/config/settings.rs의 DEFAULT_BACKUP_KEEP와 같다). 백업 안내 창도 쓴다.
export const BACKUP_KEEP_CHOICES = [2, 3, 5, 10, 0]; // 0은 모두 남김 (Rust BACKUP_KEEP_CHOICES와 같다)

let meta: SettingsData | null = null;
let current: Settings | null = null; // 마지막으로 저장된(검사를 거친) 설정
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((fn) => fn());

export function subscribeSettings(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export const getSettingsData = () => meta;
export const getSettings = () => current;
// 켠 직후(설정 화면을 아직 열지 않았을 때)에는 current가 비어 있고 meta에만 있다. 홈 배경처럼 처음부터 필요한 곳이 쓴다
export const getSettingsNow = () => current ?? meta?.settings ?? null;

// 설정 화면 정보(메모리 범위, 기본 JVM 인자, 인스턴스 정보 …)를 새로 받았다
export function setSettingsData(data: SettingsData) {
  meta = data;
  emit();
}

// 저장된 설정 값으로 바꾼다
export function fillSettings(s: Settings) {
  current = s;
  emit();
}

// 함께 켤 수 없는 두 스위치: 하나를 켜면 메인 프로세스가 다른 하나를 끈다. 말없이 꺼지면 헷갈리니 알려 준다.
const SWITCH_NAMES: Record<string, string> = { closeOnLaunch: '런처 닫기', hideToTray: '트레이로 숨기기' };

export interface SaveOptions {
  /** 저장한 뒤 화면 아래에 보일 말 ("전체 화면으로 실행: 켬"). 주지 않으면 조용히 저장한다 (실패는 늘 알린다) */
  /** 저장된 값을 보고 말이 달라지면 함수로 준다 (null이면 말하지 않는다: 그 칸이 직접 알릴 때) */
  label?: string | ((saved: Settings) => string | null);
  /** false면 [되돌리기]를 붙이지 않는다 (되돌리기 자체를 저장할 때) */
  undo?: boolean;
}

// 저장하고, 검사를 거친 값을 돌려준다 (실패하면 null). label을 주면 무엇을 바꿨는지 말하고 [되돌리기]를 붙인다.
export async function saveSettings(changes: Record<string, unknown>, opts: SaveOptions = {}): Promise<Settings | null> {
  const before = current;
  try {
    const saved: Settings = await window.launcher.setSettings(changes);
    fillSettings(saved);
    const label = typeof opts.label === 'function' ? opts.label(saved) : opts.label;
    if (label) {
      const flipped = before ? Object.keys(SWITCH_NAMES).find((key) => !(key in changes) && before[key] && !saved[key]) : null;
      const text = flipped ? `${label} · '${SWITCH_NAMES[flipped]}'는 같이 켤 수 없어서 껐어요` : label;
      // 되돌리기: 바꾼 칸(과 저절로 꺼진 칸)을 바꾸기 전 값으로 다시 저장한다
      const keys = [...Object.keys(changes), ...(flipped ? [flipped] : [])];
      const back = before ? Object.fromEntries(keys.filter((k) => k in before).map((k) => [k, before[k]])) : null;
      const undo = opts.undo !== false && back && Object.keys(back).length ? { label: '되돌리기', run: () => void saveSettings(back, { label: '되돌렸어요', undo: false }) } : undefined;
      showToast(text, false, undo, keys);
    } else if (opts.label) dropToasts(Object.keys(changes));
    return saved;
  } catch {
    // 저장에 실패해도 화면이 멈추지 않게, 저장되어 있는 값으로 되돌려 보여 준다.
    try {
      fillSettings((await window.launcher.getSettings()).settings);
    } catch {
      // 저장된 값도 못 읽으면 화면 값을 그대로 두고 안내만 한다
    }
    showToast('저장하지 못했어요. 원래 값으로 돌려놨어요. 다시 해 보세요.', true);
    return null;
  }
}

// 메인 프로세스에서 설정과 정보를 읽어 온다 (실패하면 던진다)
export async function loadSettingsData() {
  const data: SettingsData = await window.launcher.getSettings();
  setSettingsData(data);
  fillSettings(data.settings);
  return data;
}

// 설정 화면의 한 묶음으로 내려가 달라고 알린다 (다른 화면에서 "설정의 계정으로" 같은 이동을 할 때).
// 이름은 account·folders·run·window·memory·look·update·network·info (SettingsPage의 JUMP)
export function showSettingsTab(name: string) {
  window.dispatchEvent(new CustomEvent('mylauncher:settings-tab', { detail: name }));
}

// 설정 화면의 찾기 칸에 글자를 넣어 달라고 알린다 (빠른 찾기의 "설정에서 찾기")
export function searchSettings(text: string) {
  window.dispatchEvent(new CustomEvent('mylauncher:settings-search', { detail: text }));
}
