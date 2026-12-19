// 인스턴스 목록과 고른 인스턴스. 홈의 선반·인스턴스 화면이 같은 목록을 쓴다.
// 고른 것이 바뀌거나(mylauncher:instance) 목록이 바뀌면(mylauncher:instances) 다시 읽는다.
import { useSyncExternalStore } from 'react';
import { inTauri, invoke } from '../tauri';
import type { Instance, ListResult } from '../../pages/instances/types';

interface State {
  list: Instance[];
  active: string;
  loaded: boolean;
}
let state: State = { list: [], active: '', loaded: false };
const listeners = new Set<() => void>();

let reloadSeq = 0; // 늦게 온 옛 응답이 새 목록을 덮지 않게 하는 번호표
export async function reloadInstances() {
  if (!inTauri) return;
  const mine = ++reloadSeq;
  try {
    const r = await invoke<ListResult>('instances_list');
    if (mine !== reloadSeq || !r.ok) return;
    const next: State = { list: r.instances ?? [], active: r.active ?? '', loaded: true };
    if (JSON.stringify(next) === JSON.stringify(state)) return; // 그대로면 다시 그리지 않는다
    state = next;
    listeners.forEach((fn) => fn());
  } catch {
    // 못 읽으면 예전 목록을 그대로 둔다
  }
}
export function startInstances() {
  reloadInstances();
  // 다른 런처에서 가져온 모드팩에 로고가 없으면 채운다 (뒤에서 한 번, 채웠으면 목록을 다시 읽는다)
  if (inTauri) invoke<{ fixed?: number }>('import_fix_icons').then((r) => void (r.fixed && reloadInstances()), () => {});
  window.addEventListener('mylauncher:instance', reloadInstances);
  window.addEventListener('mylauncher:instances', reloadInstances);
  return () => {
    window.removeEventListener('mylauncher:instance', reloadInstances);
    window.removeEventListener('mylauncher:instances', reloadInstances);
  };
}
const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
};
export const getInstances = () => state;
export const hasServer = () => state.list.some((i) => i.managed);
export const useInstances = () => useSyncExternalStore(subscribe, () => state);

// ---- 보여 줄 그림과 글자 ----
// 사진(큰 배경): 서버 인스턴스는 1번, 나머지는 만든 순서대로 2~6번 (옆 인스턴스와 같은 사진이 되지 않게)
export function photoOf(i: Instance) {
  if (i.managed) return 'images/home/1.webp';
  const made = state.list.filter((x) => !x.managed).sort((a, b) => a.created.localeCompare(b.created) || a.id.localeCompare(b.id));
  return `images/home/${(Math.max(0, made.findIndex((x) => x.id === i.id)) % 5) + 2}.webp`;
}
// 작은 그림(프로필)의 기본: 서버가 아닌 인스턴스는 새 인스턴스 창의 모드 로더 그림 (바닐라는 잔디 블록, VersionPicker.tsx와 같은 그림)
const GRASS =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="-2 -1 30 32">' +
  '<path d="M13 1 25 8 13 15 1 8Z" fill="#79c850"/><path d="M1 8 13 15v14L1 22Z" fill="#8b5a34"/><path d="M25 8 13 15v14l12-7Z" fill="#6a4226"/>' +
  '<path d="M1 8 13 15v4.5L1 12.5Z" fill="#55a233"/><path d="M25 8 13 15v4.5l12-6.5Z" fill="#448a29"/><path d="M13 4.5 17 6.8 13 9.1 9 6.8Z" fill="#8fdc62"/>' +
  '<path d="M4 14l2 1.2v2.2L4 16.2ZM9 20l2 1.2v2.2L9 22.2Z" fill="#5e3a21"/><path d="M21 14.6 19 15.8v2.2l2-1.2Z" fill="#563320"/></svg>';
const LOADER_ART = ['forge', 'neoforge', 'fabric', 'quilt'];
export function plainArtOf(i: Instance) {
  return LOADER_ART.includes(i.loader) ? `images/loaders/${i.loader}.png` : `data:image/svg+xml;utf8,${encodeURIComponent(GRASS)}`;
}

// "오늘" "어제" "3일 전" "2달 전"
export function ago(when: string | number | null | undefined) {
  const t = typeof when === 'number' ? when : when ? Date.parse(when) : NaN;
  if (!Number.isFinite(t) || !t) return '';
  const day = (x: number) => new Date(x).setHours(0, 0, 0, 0);
  const d = Math.max(0, Math.round((day(Date.now()) - day(t)) / 86_400_000));
  return d === 0 ? '오늘' : d === 1 ? '어제' : d < 7 ? `${d}일 전` : d < 30 ? `${Math.floor(d / 7)}주 전` : d < 365 ? `${Math.floor(d / 30)}달 전` : `${Math.floor(d / 365)}년 전`;
}
// "총 12시간" (1시간 전에는 분). 기록이 없으면 빈 글자
export const playTime = (s: number) => (s >= 3600 ? `총 ${Math.floor(s / 3600).toLocaleString('ko-KR')}시간` : s >= 60 ? `총 ${Math.floor(s / 60)}분` : '');

// 켜자마자 월드로 들어가기(quickPlay)는 마인크래프트 1.20부터
export function canEnterWorld(mc: string) {
  const m = /^(\d+)\.(\d+)/.exec(mc);
  return Boolean(m && (Number(m[1]) >= 2 || Number(m[2]) >= 20));
}
