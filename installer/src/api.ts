// 화면이 설치 프로그램(Rust, installer/src-tauri/src/main.rs)에 부탁하는 일들. 화면은 이 파일만 부른다.
// 모양(Detected, Progress)은 Rust의 같은 이름 구조체와 같이 고친다.
// 브라우저 미리보기(Tauri 밖)에서는 연습용으로 흉내만 낸다. 주소 끝에 ?demo=installed 또는 ?demo=error를 붙이면 다른 화면을 볼 수 있다.
import { Channel, invoke } from '@tauri-apps/api/core';

/** 켤 때 알아보는 것: 이미 설치됐는지, 어디에 설치할지 */
export interface Detected {
  /** 이미 설치된 런처의 버전. 없으면 null */
  installedVersion: string | null;
  /** 설치 폴더 (이미 설치돼 있으면 그 폴더, 아니면 기본 폴더) */
  installDir: string;
}

export interface InstallOptions {
  installDir: string;
  desktopShortcut: boolean;
}

/** 설치 단계. 받는 동안만 취소할 수 있다 */
export type Phase = 'download' | 'verify' | 'install';

export interface Progress {
  phase: Phase;
  /** 받은 양 / 전체 (바이트). 받기 단계에서만 */
  received?: number;
  total?: number;
}

export const inTauri = '__TAURI_INTERNALS__' in window;

export async function detect(): Promise<Detected> {
  if (inTauri) return invoke<Detected>('detect');
  return demo.detect();
}

/** 폴더 고르기 창. 고르지 않으면 null */
export async function pickFolder(current: string): Promise<string | null> {
  if (inTauri) return invoke<string | null>('pick_folder', { current });
  return null;
}

/** 받기 → 서명 확인 → 설치. 취소하면 'cancelled'로 끝난다. 실패하면 오류 글자로 throw */
export async function install(opts: InstallOptions, onProgress: (p: Progress) => void): Promise<'done' | 'cancelled'> {
  if (!inTauri) return demo.install(onProgress);
  const channel = new Channel<Progress>();
  channel.onmessage = onProgress;
  try {
    return await invoke<'done' | 'cancelled'>('install', { opts, onProgress: channel });
  } catch (e) {
    throw new Error(typeof e === 'string' ? e : '설치하지 못했어요.');
  }
}

export function cancel() {
  if (inTauri) void invoke('cancel');
  else demo.cancelled = true;
}

/** 설치된 런처를 켠다 */
export async function launch(): Promise<void> {
  if (inTauri) await invoke('launch');
}

// ---- 브라우저 미리보기용 흉내 ----
const demoMode = new URLSearchParams(location.search).get('demo');
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

const demo = {
  cancelled: false,
  async detect(): Promise<Detected> {
    await wait(300);
    return {
      installedVersion: demoMode === 'installed' ? '2.0.0' : null,
      installDir: 'C:\\Users\\user\\AppData\\Local\\MyLauncher-Web',
    };
  },
  async install(onProgress: (p: Progress) => void): Promise<'done' | 'cancelled'> {
    this.cancelled = false;
    const total = 5_985_360;
    for (let received = 0; received < total; received += 150_000) {
      if (this.cancelled) return 'cancelled';
      onProgress({ phase: 'download', received, total });
      await wait(80);
    }
    if (demoMode === 'error') throw new Error('설치 파일의 서명이 맞지 않아요.');
    onProgress({ phase: 'verify' });
    await wait(400);
    onProgress({ phase: 'install' });
    await wait(1500);
    return 'done';
  },
};
