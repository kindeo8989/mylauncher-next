// 찾기 화면에서 [받기]로 시작한 모드·리소스 팩·셰이더 팩 받기. 인스턴스 화면의 해당 칸(ContentView)이 "받는 중" 줄로 보여 준다.
// 여러 개를 눌러도 한 번에 하나씩 받는다 (같은 의존 모드를 두 번 받지 않게). 끝나면 잠깐 "넣었어요"를 보이고 사라진다. 실패하면 이유를 남겨 두고 [닫기]로 지운다.
import { useSyncExternalStore } from 'react';
import { installContent } from '../../pages/instances/contentInstall';
import type { FindKind } from '../../pages/instances/content';

export interface ContentTask {
  key: string;
  instId: string;
  kind: FindKind;
  title: string;
  icon: string | null;
  world?: string; // 데이터 팩을 넣는 월드 (보여 줄 이름)
  state: 'waiting' | 'running' | 'done' | 'failed';
  error?: string;
  openUrl?: string;
}

let tasks: ContentTask[] = [];
const listeners = new Set<() => void>();
const set = (next: ContentTask[]) => {
  tasks = next;
  listeners.forEach((fn) => fn());
};
const patch = (key: string, p: Partial<ContentTask>) => set(tasks.map((t) => (t.key === key ? { ...t, ...p } : t)));
export const dismissContentTask = (key: string) => set(tasks.filter((t) => t.key !== key));

let chain: Promise<unknown> = Promise.resolve();
let serial = 0;

export function startContentTask(p: { provider: string; instId: string; kind: FindKind; projectId: string; title: string; icon: string | null; versionId?: string; world?: string; worldTitle?: string }) {
  const key = `${p.instId}:${p.kind}:${p.provider}:${p.projectId}:${++serial}`;
  set([...tasks, { key, instId: p.instId, kind: p.kind, title: p.title, icon: p.icon, world: p.worldTitle ?? p.world, state: 'waiting' }]);
  chain = chain.then(async () => {
    patch(key, { state: 'running' });
    const r = await installContent({ provider: p.provider, id: p.instId, kind: p.kind, projectId: p.projectId, title: p.title, versionId: p.versionId, world: p.world });
    if (r.ok) {
      patch(key, { state: 'done' });
      setTimeout(() => dismissContentTask(key), 3200); // 2.5초 보인 뒤 0.7초 동안 접히며 사라진다 (motion.css ct-task-out과 같은 시간)
    } else patch(key, { state: 'failed', error: r.error, openUrl: r.openUrl });
  });
}

const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
};
export const useContentTasks = () => useSyncExternalStore(subscribe, () => tasks);
