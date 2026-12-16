// 시작 화면 설정(localStorage). 계산은 launchLook.ts (시험 있음).
// 키: splashBg(on|off, 기본 끔) · splashImage(시작 화면이 읽는 그림 주소, 화면이 알아서 적는다)
// 시작 화면(splash.tsx)은 같은 출처라 같은 localStorage를 읽는다. 값이 없거나 깨져도 기본 모양으로 뜬다.
import { useSyncExternalStore } from 'react';
import { cleanSplashImage } from './launchLook';

export interface LaunchSettings {
  splashBg: boolean;
}
export const LAUNCH_DEFAULT: LaunchSettings = { splashBg: false };

const K = { splashBg: 'splashBg', image: 'splashImage' } as const;
const listeners = new Set<() => void>();
const read = (k: string) => {
  try {
    return localStorage.getItem(k);
  } catch {
    return null;
  }
};
const write = (k: string, v: string | null) => {
  try {
    if (v === null) localStorage.removeItem(k);
    else localStorage.setItem(k, v);
  } catch {
    // 저장에 실패해도 지금 화면에는 적용한다
  }
};

let state: LaunchSettings = { splashBg: read(K.splashBg) === 'on' };

export const getLaunch = () => state;
export const isLaunchDefault = (s: LaunchSettings) => s.splashBg === LAUNCH_DEFAULT.splashBg;

export function setLaunch(patch: Partial<LaunchSettings>) {
  state = { ...state, ...patch };
  write(K.splashBg, state.splashBg ? 'on' : 'off');
  if (!state.splashBg) write(K.image, null); // 끄면 기억한 그림도 지운다
  listeners.forEach((f) => f());
}
export const resetLaunch = () => setLaunch(LAUNCH_DEFAULT);

// 지금 홈 배경의 멈춘 그림 주소를 시작 화면이 읽을 자리에 적는다 (켜져 있을 때만, 우리 통로 주소만)
export function rememberSplashImage(src: string | null) {
  if (!state.splashBg) return;
  write(K.image, cleanSplashImage(src));
}

const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => listeners.delete(f);
};
export const useLaunch = () => useSyncExternalStore(subscribe, getLaunch);
