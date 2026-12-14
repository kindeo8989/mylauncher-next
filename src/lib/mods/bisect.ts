// 튕기는 모드 자동으로 찾기 (S, Rust mods/check/bisect.rs). 창은 dialogs/BisectDialog.
// 여는 곳: 튕김 안내 창의 [튕기는 모드 찾기], 런처를 켤 때 찾다가 만 인스턴스가 있으면.
import { invoke } from '../tauri';

// Rust bisect.rs view()와 같은 모양
export interface BisectState {
  id: string;
  instance: string; // 인스턴스 이름
  phase: 'test' | 'ask' | 'done';
  title: string; // 처음 튕긴 원인 줄
  byCrash: boolean; // 튕김 지문으로 자동 판단하는지
  total: number; // 시작할 때 켜진 모드 수
  suspects: number; // 남은 후보
  offSuspects: number; // 이번 판에 꺼 둔 후보
  off: number; // 이번 판에 꺼 둔 모드 (의존 때문에 같이 끈 것 포함)
  round: number; // 몇 번째 판
  left: number; // 남은 판 어림 (지금 판 포함)
  other: string; // ask: 다른 이유로 튕겼으면 그 원인 줄
  otherRounds: number; // 다른 이유로 튕긴 판 수 (결과가 틀릴 수 있음)
  culprit: { file: string; name: string } | null;
  verifying: boolean; // 마지막 확인 판 (범인 후보를 끄고 켜 봄)
  notMod: boolean; // 확인에서 범인을 꺼도 튕김: 모드 때문이 아님
  candidates: { file: string; name: string }[];
  dependents: string[]; // 범인을 끄면 같이 꺼야 하는 모드 이름
  error?: string;
}
export interface BisectResult {
  ok: boolean;
  error?: string;
  state?: BisectState | null;
}

type Listener = (s: BisectState | null) => void;
const listeners = new Set<Listener>();
export function onBisectOpen(fn: Listener) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export function openBisect(s: BisectState) {
  listeners.forEach((fn) => fn(s));
}

const failed = (e: unknown): BisectResult => ({ ok: false, error: e instanceof Error ? e.message : '하지 못했어요.' });

export async function startBisect(id: string, fp: string | null, title: string): Promise<string | null> {
  const r = await invoke<BisectResult>('bisect_start', { id, fp, title }).catch(failed);
  if (!r.ok || !r.state) return r.error ?? '시작하지 못했어요.';
  openBisect(r.state);
  return null;
}

export const bisectAnswer = (id: string, bad: boolean) => invoke<BisectResult>('bisect_answer', { id, bad }).catch(failed);
export const bisectRetry = (id: string) => invoke<BisectResult>('bisect_retry', { id }).catch(failed);
export const bisectStop = (id: string, disable: boolean) => invoke<{ ok: boolean; error?: string; disabled?: number }>('bisect_stop', { id, disable }).catch(failed);
export const bisectList = () => invoke<{ ok: boolean; list: BisectState[] }>('bisect_list').catch(() => ({ ok: false, list: [] as BisectState[] }));
