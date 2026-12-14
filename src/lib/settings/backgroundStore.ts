// 홈 배경 목록. 홈·전체 설정·인스턴스 설정이 같이 쓴다. 파일을 다루는 일은 모두 Rust(home/background.rs)가 한다.
// 동영상·gif의 멈춘 그림만 여기서 뜬다 (첫 장면을 캔버스에 그려 Rust에 보낸다).
import { useSyncExternalStore } from 'react';
import { isMoving, type BgItem } from './background';
import { inTauri, invoke } from '../tauri';
import { showToast } from '../toast';

export interface BgResult {
  ok: boolean;
  error?: string;
  canceled?: boolean;
  items?: BgItem[];
  added?: string[];
  errors?: string[];
}

export const PLAY_FAIL_TEXT = '이 동영상 형식은 재생할 수 없어요. H.264로 만든 mp4나 webm 파일을 써 주세요.';

let items: BgItem[] = [];
let started = false;
const listeners = new Set<() => void>();
const tried = new Set<string>(); // 멈춘 그림 만들기를 이미 해 본 것

function apply(r: BgResult) {
  if (!r.items) return;
  items = r.items;
  listeners.forEach((fn) => fn());
  void makePosters();
}

export async function reloadBackgrounds() {
  if (!inTauri) return;
  apply(await invoke<BgResult>('bg_list').catch((): BgResult => ({ ok: false })));
}

// 명령을 부르고, 돌려받은 목록으로 바꾸고, 안 된 이유가 있으면 알린다
export async function bgCommand(cmd: string, args?: Record<string, unknown>): Promise<BgResult> {
  const r = await invoke<BgResult>(cmd, args).catch((e): BgResult => ({ ok: false, error: String(e) }));
  apply(r);
  if (!r.ok && !r.canceled && r.error) showToast(r.error, true);
  if (r.errors?.length) showToast(r.errors.join(' / '), true);
  return r;
}

const subscribe = (fn: () => void) => {
  listeners.add(fn);
  if (!started) {
    started = true;
    void reloadBackgrounds();
  }
  return () => {
    listeners.delete(fn);
  };
};
export const useBackgrounds = () => useSyncExternalStore(subscribe, () => items);

// ---- 멈춘 그림 ----
function toJpeg(source: CanvasImageSource, width: number, height: number): string {
  const scale = Math.min(1, 1920 / width);
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  canvas.getContext('2d')!.drawImage(source, 0, 0, canvas.width, canvas.height);
  // Rust가 1MB까지만 받는다
  for (const q of [0.85, 0.7, 0.5]) {
    const url = canvas.toDataURL('image/jpeg', q);
    if (url.length < 1_300_000) return url;
  }
  return canvas.toDataURL('image/jpeg', 0.3);
}

interface Frame {
  dataUrl: string;
  width?: number; // 동영상의 원래 크기
  height?: number;
}

function firstFrameOfVideo(url: string): Promise<Frame> {
  return new Promise((resolve, reject) => {
    const v = document.createElement('video');
    const end = (fn: () => void) => {
      window.clearTimeout(timer);
      fn();
      v.onerror = v.onloadeddata = v.onseeked = null;
      v.removeAttribute('src');
      v.load();
    };
    const timer = window.setTimeout(() => end(() => reject(new Error('timeout'))), 20_000);
    v.crossOrigin = 'anonymous';
    v.muted = true;
    v.preload = 'auto';
    v.onerror = () => end(() => reject(new Error('decode')));
    v.onloadeddata = () => {
      v.currentTime = Math.min(0.1, (v.duration || 0) / 2);
    };
    v.onseeked = () => end(() => (v.videoWidth ? resolve({ dataUrl: toJpeg(v, v.videoWidth, v.videoHeight), width: v.videoWidth, height: v.videoHeight }) : reject(new Error('decode'))));
    v.src = url;
  });
}

function firstFrameOfImage(url: string): Promise<Frame> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => resolve({ dataUrl: toJpeg(img, img.naturalWidth, img.naturalHeight) });
    img.onerror = () => reject(new Error('decode'));
    img.src = url;
  });
}

let making = false;
async function makePosters() {
  if (making) return;
  making = true;
  try {
    for (;;) {
      // 크기를 아직 모르는 동영상도 다시 읽는다 (예전에 더한 배경)
      const next = items.find((i) => isMoving(i) && (!i.poster || (i.kind === 'video' && !i.width)) && !tried.has(i.id));
      if (!next) break;
      tried.add(next.id);
      try {
        const frame = await (next.kind === 'video' ? firstFrameOfVideo(next.url) : firstFrameOfImage(next.url));
        apply(await invoke<BgResult>('bg_set_poster', { id: next.id, ...frame }));
      } catch (e) {
        if (next.kind === 'video' && (e as Error).message === 'decode') showToast(`'${next.name}': ${PLAY_FAIL_TEXT}`, true);
      }
    }
  } finally {
    making = false;
  }
}
