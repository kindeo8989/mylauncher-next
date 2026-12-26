// 게임 시작 전후에 뜨는 안내 창(월드 백업, 메모리, 런처 바뀐 점)을 "열어 달라"고 요청하는 곳.
// 언제 띄울지는 옛 코드(src/lib/play/playFlow.ts)가 정하고, 여기에 요청을 남기면 해당 창(src/dialogs/*)이 열린다.
// seq는 요청마다 하나씩 늘어서, 같은 창을 연달아 열어도 React가 새 요청으로 알아본다.

export interface Request<T> {
  seq: number;
  data: T | null;
}

function makeRequestStore<T>() {
  let state: Request<T> = { seq: 0, data: null };
  const listeners = new Set<() => void>();
  return {
    subscribe(fn: () => void) {
      listeners.add(fn);
      return () => {
        listeners.delete(fn);
      };
    },
    get: () => state,
    open(data: T) {
      state = { seq: state.seq + 1, data };
      listeners.forEach((fn) => fn());
    },
  };
}

export interface BackupRequest {
  mode: string; // 안내가 끝나면 이어서 시작할 방식 ('play' / 'update')
  from: string; // 지금 깔린 모드팩 버전
  to: string; // 바뀔 모드팩 버전
}
export interface MemoryAdvice {
  recommended: number;
  current: number;
  target: number;
  limited?: boolean;
  instanceId?: string;
}
// 모드팩을 처음 시작할 때 메모리를 정하는 창 (Rust settings_first_ram)
export interface FirstRamAdvice {
  instanceId: string;
  name: string;
  recommended: number;
  target: number; // 추천값 (이 PC 상한 안)
  current: number;
  estimated: boolean; // 모드 수로 어림한 값이면 참, 모드팩이 알려 준 값이면 거짓
  modCount: number;
  limited: boolean;
  range: { totalRam: number; ramStep: number; floor: number; ceiling: number; recommendedRam: number };
}
export interface WhatsNewRequest {
  version: string;
  date: string;
  notes: string[];
}

// 실행 전 모드 확인 (Rust mods/check/conflicts.rs의 Problem과 같은 모양)
export interface ModProblem {
  kind: 'duplicate' | 'missing' | 'loader' | 'version';
  key: string;
  title: string;
  files: string[];
  fix: 'trashOlder' | 'trashUnfit' | 'disable' | 'enable' | 'findMissing' | null;
  modId: string | null;
}
export interface ConflictRequest {
  instanceId: string;
  problems: ModProblem[];
}

export const conflictRequests = makeRequestStore<ConflictRequest>();
export const backupRequests = makeRequestStore<BackupRequest>();
export const memoryRequests = makeRequestStore<MemoryAdvice>();
export const firstRamRequests = makeRequestStore<FirstRamAdvice>();
export const whatsNewRequests = makeRequestStore<WhatsNewRequest>();

// 런처 업데이트 뒤 한 번: 같은 파일 합치기로 아낄 수 있는 용량 (Rust dedup_scan)
export interface DedupOfferRequest {
  bytes: number;
  files: number;
}
export const dedupOfferRequests = makeRequestStore<DedupOfferRequest>();

// 다른 게임이 켜져 있을 때 "그래도 켤까요?" 확인 창 (dialogs/ConfirmDialog). 확인하면 onOk를 실행한다
export interface SecondLaunchRequest {
  lines: string[];
  onOk: () => void;
}
export const secondLaunchRequests = makeRequestStore<SecondLaunchRequest>();

// 일반 확인 창 (서버 밖 접속 켜기·강제 종료·모드팩 설치 등). 확인을 눌러야 onOk가 돈다
export interface ConfirmRequest {
  title: string;
  lines: string[];
  okLabel: string;
  danger?: boolean;
  extra?: { label: string; checked: boolean }; // 같이 고르는 체크 한 칸 (onOk에 체크 여부가 넘어간다)
  onOk: (extra: boolean) => void;
}
export const confirmRequests = makeRequestStore<ConfirmRequest>();
