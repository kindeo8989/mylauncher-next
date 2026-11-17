// 서버 상태 (Rust home/server.rs·mod.rs가 만든다). 온라인이면 인원·버전·접속자, 오프라인이면 이유(reason)가 들어 있다.
export interface ServerStatus {
  address: string;
  online: boolean;
  reason?: string; // 오프라인일 때: dns / timeout / error / invalid-response
  players?: number | null;
  maxPlayers?: number | null;
  version?: string | null;
  sample?: { id: string; name: string }[];
  latencyMs?: number;
}

// 연결 진단 결과 (Rust home/net.rs). overall: ok(모두 정상) / warn(일부 문제) / bad(인터넷 안 됨)
export interface NetItem {
  id: string;
  label: string;
  ok: boolean;
  ms: number;
  reason?: string;
}
export interface NetResult {
  checkedAt: number;
  overall: 'ok' | 'warn' | 'bad';
  internetDown: boolean;
  items: NetItem[];
  lines: string[]; // 로그에 남길 줄
}
// 홈 위쪽 알약들이 보여 주는 서버 상태와 연결 진단 결과를 모아 두는 곳.
// 서버 상태는 홈의 서버 알약이, 연결 진단은 홈의 연결 알약·로그 화면의 "연결 진단" 버튼·설정 > 정보의 연결 상태 카드가 나눠 쓴다.


function makeStore<S>(initial: S) {
  let state = initial;
  const listeners = new Set<() => void>();
  return {
    get: () => state,
    set: (patch: Partial<S>) => {
      state = { ...state, ...patch };
      listeners.forEach((fn) => fn());
    },
    subscribe: (fn: () => void) => {
      listeners.add(fn);
      return () => {
        listeners.delete(fn);
      };
    },
  };
}

// ---- 서버 상태 ----
// 메인 프로세스가 실제 서버에 물어본 결과를 보여 주고, 30초마다 다시 확인한다.
export const SERVER_CHECK_INTERVAL_MS = 30_000;
const server = makeStore<{ status: ServerStatus | null }>({ status: null }); // 아직 못 받았으면 null ("서버 확인 중…")
export const subscribeServer = server.subscribe;
export const getServer = server.get;

let serverRunning = false;
let serverCheckedAt = 0;
export async function refreshServerStatus(force = false) {
  // 이미 확인 중이거나 창이 가려져 있으면 건너뛴다. (앱을 켠 직후 첫 확인(force)은 가려져 있어도 한다.)
  if (serverRunning || (document.hidden && !force)) return;
  serverCheckedAt = Date.now();
  serverRunning = true;
  try {
    server.set({ status: (await window.launcher.getServerStatus()) as ServerStatus });
  } catch {
    // 메인 프로세스와 대화가 안 돼도 화면은 멈추지 않고 오프라인으로 보여 준다.
    server.set({ status: { address: '서버', online: false, reason: 'error' } });
  } finally {
    serverRunning = false;
  }
}

// 켤 때 한 번 확인하고 30초마다 다시 확인한다. 돌려주는 함수를 부르면 멈춘다.
export function startServerStatus() {
  refreshServerStatus(true);
  const timer = setInterval(() => refreshServerStatus(), SERVER_CHECK_INTERVAL_MS);
  const onVisible = () => {
    if (!document.hidden && Date.now() - serverCheckedAt > SERVER_CHECK_INTERVAL_MS) refreshServerStatus();
  };
  document.addEventListener('visibilitychange', onVisible);
  return () => {
    clearInterval(timer);
    document.removeEventListener('visibilitychange', onVisible);
  };
}

// ---- 연결 진단 ----
// 런처가 쓰는 곳(GitHub, Mojang, Forge, 마이크로소프트 로그인, 공지 서버)에 접속해 본 결과. 확인하는 일은 하나(runNetCheck)이고, 여러 곳이 같은 결과를 나눠 쓴다.
// 켤 때 한 번 확인하고, 그 뒤에는 누를 때만 다시 확인한다.
const net = makeStore<{ result: NetResult | null; checking: boolean }>({ result: null, checking: false });
export const subscribeNet = net.subscribe;
export const getNet = net.get;

let netPending: Promise<NetResult | null> | null = null;
// 확인을 시작한다. 이미 확인 중이면 새로 시작하지 않고 진행 중인 결과를 같이 쓴다. 결과 { ...결과, lines } 또는 null(확인 못 함)
export function runNetCheck(): Promise<NetResult | null> {
  if (!netPending) {
    net.set({ checking: true });
    netPending = window.launcher
      .checkConnections()
      .then((result) => {
        net.set({ result: result as NetResult });
        return result as NetResult;
      })
      .catch(() => null)
      .finally(() => {
        netPending = null;
        net.set({ checking: false });
      });
  }
  return netPending;
}
