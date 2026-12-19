// Tauri(Rust 쪽)와 대화하는 입구. 브라우저에서 화면만 열어 볼 때도 오류 없이 돌도록, Tauri 안인지 먼저 확인한다.
import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { getCurrentWindow, type Window } from '@tauri-apps/api/window';
import { friendlyError, friendlyResult } from './friendlyError';

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) return Promise.reject(new Error(`Tauri 밖에서는 ${cmd}를 쓸 수 없어요.`));
  return tauriInvoke<T>(cmd, args).then(friendlyResult, (e: unknown) => {
    throw typeof e === 'string' ? friendlyError(e) : e;
  });
}

export function appWindow(): Window | null {
  return inTauri ? getCurrentWindow() : null;
}
