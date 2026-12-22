// 내 서버 목록과 지금 상태. 서버 화면·위쪽 메뉴의 초록 점이 같이 쓴다.
// Rust가 보내는 server:state(상태·접속자)·server:install(받는 진행)·server:installed(받기 끝)를 들으며 목록을 맞춘다.
import { listen } from '@tauri-apps/api/event';
import { useSyncExternalStore } from 'react';
import type { InstallLine, ListReply, Server, ServerState, OpenStatus } from '../../pages/servers/types';
import { inTauri, invoke } from '../tauri';
import { PatchLog } from './patchLog';
import { setServersRunning } from './playStore';

interface State {
  list: Server[];
  loaded: boolean;
  installs: Record<string, InstallLine>; // 받는 중인 서버의 진행
  failed: Record<string, string>; // 받기에 실패한 서버의 이유
}

let state: State = { list: [], loaded: false, installs: {}, failed: {} };
const listeners = new Set<() => void>();
const set = (next: State) => {
  state = next;
  setServersRunning(runningCount(next.list)); // 런처 업데이트 설치를 막는 데 쓴다 (켜진 서버가 있으면 설치 안 함)
  listeners.forEach((fn) => fn());
};

// 목록을 읽는 동안 온 상태 알림은 기억해 두었다가, 읽은 목록 위에 다시 입힌다 (늦게 온 옛 목록이 "켜짐"을 "꺼짐"으로 되돌리지 못하게).
const lateLog = new PatchLog<Server>();
let readSeq = 0; // 읽기를 시작한 차례
let appliedSeq = 0; // 목록에 반영한 가장 새 읽기

export async function reloadServers() {
  if (!inTauri) return;
  const mine = ++readSeq;
  const log = lateLog.begin();
  let list: Server[] | undefined;
  try {
    const r = await invoke<ListReply>('server_list');
    if (r.ok) list = r.servers ?? [];
  } catch {
    // 못 읽으면 예전 목록을 그대로 둔다
  }
  const merged = lateLog.finish(log, list);
  if (!merged || mine < appliedSeq) return; // 더 늦게 시작한 읽기가 이미 반영됐으면 이 옛 목록은 버린다
  appliedSeq = mine;
  set({ ...state, list: merged, loaded: true });
}

// "서버 파일 받는 중... 42% · 3.4MB/s" 같은 줄에서 단계 이름과 퍼센트를 읽는다
function parseInstallLine(line: string, prev?: InstallLine): InstallLine {
  const stage = line.match(/^단계:\s*(.+)$/);
  if (stage) return { text: stage[1], percent: null, detail: '' };
  const pct = line.match(/^(.+?)\.\.\.\s*(\d{1,3})%(?:\s*·\s*(.+))?$/);
  if (pct) return { text: pct[1], percent: Math.min(100, Number(pct[2])), detail: pct[3] ?? '' };
  return { text: prev?.text ?? '서버 파일 받는 중', percent: prev?.percent ?? null, detail: line };
}

// 목록을 바꾼다. 읽는 중인 목록이 있으면 그 위에도 같은 변경을 입힌다.
function patchList(fn: (list: Server[]) => Server[]) {
  lateLog.record(fn);
  set({ ...state, list: fn(state.list) });
}
function patch(id: string, fn: (s: Server) => Server) {
  patchList((list) => list.map((s) => (s.id === id ? fn(s) : s)));
}

export function startServers() {
  reloadServers();
  if (!inTauri) return undefined;
  const subs = [
    listen<{ id: string; state: ServerState; players: string[] }>('server:state', (e) => patch(e.payload.id, (s) => ({ ...s, state: e.payload.state, players: e.payload.players }))),
    listen<{ id: string; status: OpenStatus | null }>('server:upnp', (e) => patch(e.payload.id, (s) => ({ ...s, upnpStatus: e.payload.status }))),
    listen<{ id: string; sleeping: boolean; error: string | null }>('server:sleep', (e) => patch(e.payload.id, (s) => ({ ...s, sleeping: e.payload.sleeping, sleepError: e.payload.error }))),
    listen<{ id: string; status: OpenStatus | null }>('server:playit', (e) => patch(e.payload.id, (s) => ({ ...s, playitStatus: e.payload.status }))),
    listen<{ id: string; line: string }>('server:install', (e) => {
      const { id, line } = e.payload;
      const { [id]: _gone, ...failed } = state.failed;
      lateLog.record((list) => list.map((s) => (s.id === id ? { ...s, installing: true } : s)));
      set({ ...state, failed, installs: { ...state.installs, [id]: parseInstallLine(line, state.installs[id]) }, list: state.list.map((s) => (s.id === id ? { ...s, installing: true } : s)) });
    }),
    listen<{ id: string; ok: boolean; error?: string }>('server:installed', (e) => {
      const { id, ok, error } = e.payload;
      const { [id]: _done, ...installs } = state.installs;
      set({ ...state, installs, failed: ok ? state.failed : { ...state.failed, [id]: error ?? '받지 못했어요.' } });
      reloadServers();
    }),
  ];
  return () => subs.forEach((p) => p.then((off) => off()));
}

export function useServers() {
  return useSyncExternalStore(
    (fn) => {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
    () => state,
  );
}

// "내 서버"는 숨겨 둔 기능이다(2026-12-23): 만들어 둔 서버가 있는 사람에게만 메뉴·만들기 버튼을 보인다 (서버를 끄거나 월드를 꺼낼 길은 남긴다).
export const serversShown = () => state.list.length > 0;
export const useServersShown = () => useServers().list.length > 0;

export const runningCount = (list: Server[]) => list.filter((s) => s.state !== 'stopped').length;

// 받기에 실패한 이유를 지운다 (다시 시도·지우기 전)
export function clearFailed(id: string) {
  const { [id]: _gone, ...failed } = state.failed;
  set({ ...state, failed });
}
