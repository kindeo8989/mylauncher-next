// 모드팩이 "CurseForge에서 따로 받으세요"라고 적어 둔 파일 받기 (Rust packs/checker.rs).
import { instanceChanged } from '../play/playFlow';
import { invoke } from '../tauri';
import { showToast } from '../toast';

export async function fetchCheckerFiles(id: string): Promise<boolean> {
  showToast('따로 받아야 하는 파일을 받는 중이에요…');
  const r = await invoke<{ ok: boolean; error?: string; got?: number; manual?: unknown[] }>('packs_checker_fetch', { id }).catch(() => null);
  if (!r?.ok) {
    showToast(r?.error ?? '받지 못했어요.', true);
    return false;
  }
  const left = r.manual?.length ?? 0;
  showToast(left ? `${r.got ?? 0}개를 받았어요. ${left}개는 직접 받아야 해요. (인스턴스 개요에서 '받으러 가기')` : `${r.got ?? 0}개를 받았어요.`);
  window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: id }));
  instanceChanged();
  return true;
}
