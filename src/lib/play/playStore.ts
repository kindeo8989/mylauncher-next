import type { UpdateState } from '../../bridge/types';
import type { SettingsData } from '../settings/settingsStore';
import { showToast } from '../toast';
import { installBlockText } from './installBlock';
// 홈 플레이 바와 런처 업데이트 알약이 보여 주는 정보를 모아 두는 곳.
// 게임 시작·받기·안내 창 같은 "하는 일"은 아직 옛 코드(src/lib/play/playFlow.ts)가 맡고, 그 결과로 정해진 "보여 줄 모양"(PlayView)만 여기로 보낸다.
// React 화면(플레이 바, 사이드바 점, 업데이트 알약, 설정 > 업데이트 칸)은 이 값을 그리기만 한다.

// 플레이 바가 한 번에 보여 줄 모양 (play.ts의 renderPlay가 상태를 보고 정한다)
export interface PlayView {
  mark: string; // 상태 점 종류: ok / update / login / running / error
  title: string;
  sub: string;
  subAccent: string; // 설명 줄 뒤에 금색으로 붙는 글 ("1.0.13 새 버전")
  label: string; // 플레이 버튼 글자
  icon: string; // 플레이 버튼 아이콘 (윈도우 아이콘 글꼴의 글자)
  busy: boolean; // 받는 중·실행 중이라 버튼을 못 누른다
  playing: boolean; // 게임 창이 뜬 뒤
  progress: number | null; // 받는 중 진행률(0~100), 모르면 null
  cancellable: boolean; // 받는 중·준비 중일 때만 취소(X)가 나온다
  cancelling: boolean;
  errorLink: boolean; // 실패했을 때만 "로그 보기" 링크를 보인다
  mainDisabled: boolean;
  running: boolean; // 게임 시작을 눌러서 끝날 때까지 true
  phase: string; // 'prep'(받는 중·준비 중) 또는 'playing'(게임 창이 뜬 뒤)
  update: string; // 서버 모드: 'pending' / 'ok' / 'new' / 'failed'
  packUpdate: string | null; // 고른 인스턴스의 모드팩에 새 버전이 있으면 그 이름
  step: 'login' | 'download' | 'play'; // 플레이까지 남은 차례 (홈의 3단계 표시: 로그인 → 받기 → 플레이)
  fresh: boolean; // 아직 게임 파일을 한 번도 받지 않았다 (처음 받는 사람에게는 '새로 나왔어요' 같은 알림을 띄우지 않는다)
  getOnly: boolean; // 받을 것이 있다 (플레이 메뉴의 '받기만 하기')
  prefetch: boolean; // 로그인 전이라도 게임 파일을 먼저 받을 수 있다 (플레이 메뉴의 '로그인 없이 먼저 받기')
  gamesRunning: number; // 켜진 게임 수 (모든 인스턴스)
}

// 런처 자신의 업데이트 상태 (메인 프로세스가 알려 준다). 모양은 bridge/types.ts
export type { UpdateState };

// 플레이 바의 버튼이 부르는 일 (옛 play.ts가 자기 함수들을 등록한다)
export interface PlayActions {
  primary: () => void; // 가운데 큰 버튼
  startGame: (mode: string) => void; // 'verify' = 게임 파일 검사하고 고치기
  cancel: () => void;
  launch: (mode: string, opts?: { skipModCheck?: boolean }) => void; // 메모리 안내 창 다음부터 이어서 시작 (모드 확인 창의 [그래도 시작]은 skipModCheck)
  skipMemoryAdvice: (recommended: number) => void; // "그대로 시작": 같은 권장값으로는 다시 묻지 않는다
  applyInstanceInfo: (data: SettingsData) => void; // 인스턴스 메모리를 바꾼 뒤 홈을 맞춘다
  markBackupNoticeSeen: () => void; // 백업 안내를 봤다고 기억한다 (저장하지 못했을 때도 이번엔 다시 묻지 않게)
}

let view: PlayView | null = null;
let update: UpdateState = { status: 'idle' };
const noop = () => {};
let actions: PlayActions = { primary: noop, startGame: noop, cancel: noop, launch: noop, skipMemoryAdvice: noop, applyInstanceInfo: noop, markBackupNoticeSeen: noop };
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((fn) => fn());

export function subscribePlay(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export const getPlayView = () => view;
export const getUpdateState = () => update;
export const getPlayActions = () => actions;

export function publishPlayView(next: PlayView) {
  view = next;
  emit();
}
export function registerPlayActions(next: PlayActions) {
  actions = next;
}

// 게임을 받거나 하는 중에 설치하면 런처가 꺼지면서 게임도 멈출 수 있어서, 그동안은 설치를 막는다.
// 켜진 서버가 있을 때도 막는다 (런처가 꺼지면 서버만 화면 없이 남는다). 서버 수는 serverStore가 알려 준다.
export function installBlockedReason() {
  return installBlockText(view, serversRunning);
}
let serversRunning = 0;
export function setServersRunning(n: number) {
  if (n === serversRunning) return;
  serversRunning = n;
  emit();
}

// 받아 둔 새 런처를 설치한다 ([다시 시작하고 설치] 버튼들이 같이 쓴다). 시작하면 런처가 곧 꺼진다.
// 못 하면 이유를 알린다. 안 그러면 버튼을 눌러도 아무 일이 없는 것처럼 보인다.
let installing = false; // 꺼지기 전에 또 눌러도 설치 프로그램이 두 번 뜨지 않게
export async function installLauncherUpdate() {
  if (installing || installBlockedReason()) return;
  installing = true;
  const r = await window.launcher.installUpdate().catch((e) => ({ ok: false as const, error: String(e) }));
  if (r.ok) return;
  installing = false;
  showToast(r.error, true);
}

// 런처 업데이트 상태를 받기 시작한다. 돌려주는 함수를 부르면 멈춘다.
export function startUpdateWatch() {
  const set = (state: UpdateState) => {
    update = state;
    emit();
  };
  const stop = window.launcher.onUpdateState(set);
  window.launcher
    .getUpdateState()
    .then(set)
    .catch(() => {});
  return stop;
}
