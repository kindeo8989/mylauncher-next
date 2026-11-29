import type { SettingsData } from './settingsStore';
// 홈 플레이 바와 런처 업데이트 알약이 보여 주는 정보를 모아 두는 곳.
// 게임 시작·받기·안내 창 같은 "하는 일"은 아직 옛 코드(src/lib/playFlow.ts)가 맡고, 그 결과로 정해진 "보여 줄 모양"(PlayView)만 여기로 보낸다.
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
  prefetch: boolean; // 로그인 전이라도 게임 파일을 먼저 받을 수 있다 (플레이 메뉴의 '로그인 없이 먼저 받기')
}

// 런처 자신의 업데이트 상태 (메인 프로세스가 알려 준다)
export interface UpdateState {
  status: string; // idle / dev / checking / none / downloading / ready / error
  version?: string;
  percent?: number;
  error?: string;
}

// 플레이 바의 버튼이 부르는 일 (옛 play.ts가 자기 함수들을 등록한다)
export interface PlayActions {
  primary: () => void; // 가운데 큰 버튼
  startGame: (mode: string) => void; // 'verify' = 게임 파일 검사하고 고치기
  cancel: () => void;
  launch: (mode: string) => void; // 안내 창을 거치지 않고 바로 시작 (메모리 안내 창이 쓴다)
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
export function installBlockedReason() {
  if (!view?.running) return '';
  return view.phase === 'playing' ? '게임을 끄면 설치할 수 있어요' : '게임 받기가 끝나면 설치할 수 있어요';
}

// 사이드바 아래 점: 서버 모드가 바뀌었거나, 런처 새 버전이 준비됐거나, 고른 인스턴스의 모드팩에 새 버전이 있을 때
// 다른 인스턴스를 골라 둔 동안에도 RPG 서버 모드에 받을 게 있으면 점을 켠다 (playFlow의 refreshServerDot이 정한다)
let serverPending = false;
export function setServerPending(next: boolean) {
  if (serverPending === next) return;
  serverPending = next;
  emit();
}
export function navDotVisible() {
  // 처음 받는 사람(fresh)에게는 서버 모드 점을 켜지 않는다: 플레이 버튼 아래 안내가 이미 말한다
  return (view?.update === 'new' && !view.fresh) || update.status === 'ready' || Boolean(view?.packUpdate) || serverPending;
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
