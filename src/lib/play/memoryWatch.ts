// 게임 메모리 (Rust game/perf/metrics.rs): 게임 중에 메모리가 모자라 보이면 토스트로 한 번 알린다. 그래프는 개요의 MemoryCard가 그린다.
import { listen } from '@tauri-apps/api/event';
import { formatRam } from '../format';
import { showSettingsTab } from '../settings/settingsStore';
import { inTauri } from '../tauri';
import { showToast } from '../toast';

export interface MemoryWarning {
  kind: 'heap' | 'pc';
  maxMb: number;
  suggestMb: number | null; // heap: 올려 볼 값 (이미 PC 상한이면 null)
  instance?: string; // 어느 인스턴스의 게임인지 (게임을 같이 켰을 때 구분용, 경고 이벤트에만)
}

// game_memory 결과. points는 [게임이 켜진 뒤 초, 게임 프로세스 MB|null, Java heap MB|null, PC 남은 MB]
export interface GameMemory {
  ok: boolean;
  has: boolean;
  running?: boolean;
  maxMb?: number;
  totalMb?: number;
  gcLog?: boolean;
  points?: [number, number | null, number | null, number][];
  warning?: MemoryWarning | null;
}

export function warningText(w: MemoryWarning) {
  if (w.kind === 'pc') return 'PC 메모리가 거의 없어요. 브라우저 같은 다른 프로그램을 닫아 보세요.';
  if (w.suggestMb) return `게임에 준 메모리(${formatRam(w.maxMb)})를 거의 다 쓰고 있어요. ${formatRam(w.suggestMb)}로 올려 볼까요?`;
  return `게임에 준 메모리(${formatRam(w.maxMb)})를 거의 다 쓰고 있어요. 이 PC에서 더 줄 수는 없어서, 모드를 줄이거나 다른 프로그램을 닫아 보세요.`;
}

// 켤 때 한 번 (App.tsx). 돌려주는 함수를 부르면 멈춘다.
export function startMemoryWarnings() {
  if (!inTauri) return () => {};
  const off = listen<MemoryWarning>('game:memory-warning', (e) => {
    const w = e.payload;
    showToast(`${w.instance ? `[${w.instance}] ` : ''}${warningText(w)}`, true, w.kind === 'heap' && w.suggestMb ? { label: '메모리 설정', run: () => showSettingsTab('memory') } : undefined);
  });
  return () => {
    void off.then((f) => f());
  };
}
