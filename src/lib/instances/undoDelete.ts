// 모드 지우기 뒤의 안내와 [되돌리기]. 지운 파일만 되살린다 (Rust game/safety/timemachine.rs tm_restore deleted).
import { josa } from '../josa';
import { invoke } from '../tauri';
import { showToast } from '../toast';

// inst_mod_delete·inst_mods_delete_many가 덧붙이는 값
export interface DeleteInfo {
  undo?: number | null; // 되돌리기 번호. 없으면 되돌릴 수 없다 (휴지통에만 있다)
  neededBy?: string[]; // 지운 모드를 필요로 하는 남은 모드
}
interface UndoResult {
  ok: boolean;
  error?: string;
  restored?: number;
  conflicts?: string[];
}

export function neededText(names: string[] = []): string {
  if (!names.length) return '';
  const more = names.length > 3 ? ` 외 ${names.length - 3}개` : '';
  return ` ${josa(names.slice(0, 3).join(', ') + more, '이/가')} 필요로 하던 모드예요.`;
}

async function undo(id: string, time: number) {
  const r = await invoke<UndoResult>('tm_restore', { id, time, deleted: true }).catch((e): UndoResult => ({ ok: false, error: String(e) }));
  // 게임을 켜 둔 때처럼 안 되면 다시 누를 수 있게
  if (!r.ok) return showToast(r.error ?? '되돌리지 못했어요.', true, { label: '되돌리기', run: () => void undo(id, time) });
  window.dispatchEvent(new CustomEvent('mylauncher:inst-files', { detail: id }));
  if (r.conflicts?.length) showToast(`${r.restored ? `${r.restored}개를 되돌렸어요. ` : ''}같은 이름의 파일이 이미 있어 그대로 뒀어요: ${r.conflicts.join(', ')}`, true);
  else showToast('되돌렸어요.');
}

// 되돌릴 수 있으면 안내를 띄우고 true. 아니면 false (부른 쪽이 휴지통 안내를 보인다)
export function offerUndo(id: string, info: DeleteInfo, text: string): boolean {
  const time = info.undo;
  if (!time) return false;
  showToast(text + neededText(info.neededBy), false, { label: '되돌리기', run: () => void undo(id, time) });
  return true;
}
