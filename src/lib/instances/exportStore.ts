// 인스턴스 내보내기가 지금 어디까지 왔는지. 내보내기 창을 닫아도 계속 만들어지므로,
// 진행 상황은 창이 아니라 여기에 두고 위쪽 ↓ 창(TasksButton)과 내보내기 창이 같이 본다.
import { listen } from '@tauri-apps/api/event';
import { useSyncExternalStore } from 'react';
import { invoke } from '../tauri';

export interface ExportTask {
  name: string;
  text: string;
  percent: number;
}
export interface ExportResult {
  ok: boolean;
  error?: string;
  path?: string;
  files?: number;
  linked?: number;
  skipped?: number;
  unlinked?: string[];
  unlinkedCount?: number;
}
export interface ExportDone {
  text: string;
  bad: boolean;
}

let task: ExportTask | null = null;
let done: ExportDone | null = null;
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((fn) => fn());
const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
};
export const getExportTask = () => task;
export const getExportDone = () => done;
export const subscribeExport = subscribe;
export const useExportTask = () => useSyncExternalStore(subscribe, getExportTask);

// 내보내기를 시작한다. 이미 하나가 돌고 있으면 새로 시작하지 않고 거절한다.
export async function startExport(name: string, args: Record<string, unknown>): Promise<ExportResult> {
  if (task) return { ok: false, error: '다른 내보내기가 아직 만들어지는 중이에요.' };
  task = { name, text: '준비하는 중', percent: 0 };
  done = null;
  emit();
  const off = await listen<{ text: string; percent: number }>('inst-export:progress', (e) => {
    if (!task) return;
    task = { ...task, text: e.payload.text, percent: e.payload.percent };
    emit();
  });
  try {
    const r = await invoke<ExportResult>('inst_export', args);
    done = r.ok ? { text: `"${name}" 내보내기를 마쳤어요.`, bad: false } : { text: r.error ?? '내보내지 못했어요.', bad: true };
    return r;
  } catch (e) {
    done = { text: String(e), bad: true };
    return { ok: false, error: String(e) };
  } finally {
    off();
    task = null;
    emit();
  }
}
