// 모드팩 설치·업데이트 진행 상황을 한곳에 모은다 (위쪽 줄 "받는 중" 창이 그린다).
// Rust가 보내는 packs:state와, 마켓이 설치를 시작할 때 보내는 mylauncher:pack-started를 듣는다.
import { listen } from '@tauri-apps/api/event';
import { inTauri } from '../tauri';
import type { PackStarted } from '../play/playFlow';
import type { Installing, PackState } from '../../pages/instances/types';
import { packResultLine } from './packResult';
import { newTrack, trackLog, type After, type Track } from './installTrack';

// 다시 시도할 수 있게 실패한 설치·업데이트 (Rust가 retry를 보냈을 때만. 취소는 아니다)
export interface PackFailed {
  task: Installing; // 멈출 때의 이름·막대
  id: string | null; // 업데이트면 그 인스턴스
  icon: string | null;
  error: string;
  after?: After;
  track: Track;
}

let current: Installing | null = null;
let lastDone: { text: string; bad: boolean; state: PackState } | null = null; // 마지막으로 끝난 일 (창에 한 줄로 남긴다)
let failed: PackFailed | null = null;
let track = newTrack(0);
let icon: string | null = null; // 지금 설치하는 것의 그림 (찾기 화면이 알려 준다)
let nextIcon: string | null = null; // 다시 시도할 때 이어 쓸 그림
let endedAt = 0;
let updatingId: string | null = null; // 이 인스턴스는 새로 설치가 아니라 모드팩 업데이트다 (글자를 "업데이트"로)
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((fn) => fn());

export function subscribePackTask(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export const getPackTask = () => current;
export const getPackDone = () => lastDone;
export const getPackFailed = () => failed;
export const getPackTrack = () => track;
// 방금 끝났다: 인터넷이 끊겨 있으면 "시작했어요"(pack-started)보다 실패 알림이 먼저 올 수 있다. 그때 "준비하는 중"을 새로 만들면 끝나지 않는 줄이 남는다
export const packJustEnded = () => !current && Date.now() - endedAt < 1500;
// [다시 시도] 직전에 부른다: 같은 그림과 업데이트하던 인스턴스를 이어 쓴다. 돌려주는 함수는 시작하지 못했을 때 부른다
export function preparePackRetry() {
  nextIcon = failed?.icon ?? null;
  if (failed?.id) updatingId = failed.id;
  return () => {
    nextIcon = null;
    updatingId = null;
  };
}
export function clearPackFailed() {
  if (!failed) return;
  failed = null;
  emit();
}
// 지금 받는 모드팩이 들어가는 인스턴스. 업데이트는 첫 알림에 id가 없을 수 있어 미리 적어 둔 것을 쓴다
export const getPackTarget = () => (current ? (current.id ?? updatingId) : null);
// 모드팩 업데이트를 시작하기 직전에 부른다. 시작하지 못했으면 null로 지운다.
export function markPackUpdate(id: string | null) {
  updatingId = id;
}

// 새 일이 시작됐다: 걸린 시간을 처음부터 재고, 지난 실패는 치운다
function begin() {
  track = newTrack(Date.now());
  failed = null;
  icon = nextIcon;
  nextIcon = null;
}

// 켤 때 한 번 (App.tsx). 돌려주는 함수를 부르면 멈춘다.
export function startPackWatch() {
  const onStart = (e: Event) => {
    const d = (e as CustomEvent<PackStarted>).detail;
    if (packJustEnded()) {
      if (failed) failed = { ...failed, icon: d.icon };
      return emit();
    }
    if (current) {
      icon = d.icon;
      return;
    }
    begin();
    icon = d.icon;
    current = { id: null, name: d.title, text: '준비하는 중', percent: null, detail: '' };
    emit();
  };
  window.addEventListener('mylauncher:pack-started', onStart);
  const stop = inTauri
    ? listen<PackState>('packs:state', (e) => {
        const s = e.payload;
        if (s.state === 'running') {
          if (!current) begin();
          const id = s.instanceId ?? null;
          current = { id, name: s.name ?? '모드팩', text: s.text ?? '받는 중', percent: s.percent ?? null, detail: s.detail ?? '', update: s.update ?? (id !== null && id === updatingId) };
        } else {
          const name = current?.name ?? s.result?.name ?? '모드팩';
          lastDone = { ...packResultLine(s, name, Boolean(current?.update)), state: s };
          failed = s.state === 'error' && s.retry && current ? { task: current, id: s.update ? (current.id ?? updatingId) : null, error: s.error ?? '', after: s.after, track, icon } : null;
          current = null;
          endedAt = Date.now();
          updatingId = null;
        }
        emit();
      })
    : null;
  // 파일 조각을 실제로 받은 초에만 온다 (packs/received.rs)
  const stopReceived = inTauri
    ? listen('packs:received', () => {
        if (!current) return;
        track = { ...track, lastAt: Date.now() };
        emit();
      })
    : null;
  const stopLog = inTauri
    ? listen<string>('game:log', (e) => {
        if (!current) return;
        const next = trackLog(track, String(e.payload));
        if (next === track) return;
        track = next;
        emit();
      })
    : null;
  return () => {
    window.removeEventListener('mylauncher:pack-started', onStart);
    stop?.then((f) => f());
    stopReceived?.then((f) => f());
    stopLog?.then((f) => f());
  };
}
