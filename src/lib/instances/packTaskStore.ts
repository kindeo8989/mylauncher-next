// 모드팩 설치·업데이트 진행 상황을 한곳에 모은다 (위쪽 줄 "받는 중" 창이 그린다).
// Rust가 보내는 packs:state와, 마켓이 설치를 시작할 때 보내는 mylauncher:pack-started를 듣는다.
import { listen } from '@tauri-apps/api/event';
import { inTauri } from '../tauri';
import type { PackStarted } from '../play/playFlow';
import type { Installing, PackState } from '../../pages/instances/types';

let current: Installing | null = null;
let lastDone: { text: string; bad: boolean } | null = null; // 마지막으로 끝난 일 (창에 한 줄로 남긴다)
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
// 모드팩 업데이트를 시작하기 직전에 부른다. 시작하지 못했으면 null로 지운다.
export function markPackUpdate(id: string | null) {
  updatingId = id;
}

// 켤 때 한 번 (App.tsx). 돌려주는 함수를 부르면 멈춘다.
export function startPackWatch() {
  const onStart = (e: Event) => {
    if (current) return;
    current = { id: null, name: (e as CustomEvent<PackStarted>).detail.title, text: '준비하는 중', percent: null, detail: '' };
    emit();
  };
  window.addEventListener('mylauncher:pack-started', onStart);
  const stop = inTauri
    ? listen<PackState>('packs:state', (e) => {
        const s = e.payload;
        if (s.state === 'running') {
          const id = s.instanceId ?? null;
          current = { id, name: s.name ?? '모드팩', text: s.text ?? '받는 중', percent: s.percent ?? null, detail: s.detail ?? '', update: id !== null && id === updatingId };
        } else {
          const name = current?.name ?? s.result?.name ?? '모드팩';
          const what = current?.update ? '업데이트' : '설치';
          current = null;
          updatingId = null;
          lastDone = s.state === 'done' ? { text: `'${s.result?.name ?? name}' ${what}를 마쳤어요.`, bad: false } : { text: s.error?.includes('취소') ? `'${name}' ${what}를 취소했어요.` : `'${name}' ${what} 실패: ${s.error ?? ''}`, bad: !s.error?.includes('취소') };
        }
        emit();
      })
    : null;
  return () => {
    window.removeEventListener('mylauncher:pack-started', onStart);
    stop?.then((f) => f());
  };
}
