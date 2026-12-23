// 모드·리소스 팩·셰이더 팩을 인스턴스에 넣는다. 인스턴스의 받기 화면(ContentMarket)과 찾기 화면의 넣을 곳 고르기 창(find/TargetDialog)이 같이 쓴다.
// versionId가 없으면 그 인스턴스에 맞는 가장 새 정식 버전. 성공하면 안내를 띄우고 인스턴스 화면의 목록을 새로 읽게 한다.
import { josa } from '../../lib/josa';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import type { FindKind } from './content';
import type { FindResult, ModVersion } from './types';

export type InstallOutcome = { ok: true } | { ok: false; error: string; openUrl?: string };

export async function installContent(p: { provider: string; id: string; kind: FindKind; projectId: string; title: string; versionId?: string; world?: string }): Promise<InstallOutcome> {
  const { provider, id, kind, projectId, title } = p;
  try {
    let vid = p.versionId;
    if (!vid) {
      const v = await invoke<{ ok: boolean; error?: string; versions?: ModVersion[] }>('inst_find_versions', { provider, id, kind, projectId });
      vid = (v.versions?.find((x) => x.type === 'release') ?? v.versions?.[0])?.id;
      if (!v.ok || !vid) return { ok: false, error: v.error ?? '이 인스턴스에 맞는 버전이 없어요.' };
    }
    const r = await invoke<FindResult>('inst_find_install', { provider, id, kind, projectId, versionId: vid, world: p.world });
    if (!r.ok) return { ok: false, error: r.error ?? '받지 못했어요.', openUrl: r.openUrl };
    const more = (r.added?.length ?? 1) - 1;
    const skipped = (r.skipped?.length ? ` (건너뜀: ${r.skipped.join(' / ')})` : '') + (r.warnings?.length ? ` ${r.warnings.join(' ')}` : '');
    // 받은 것이 모두 검사에 걸려 빠졌으면 "넣었어요"라고 하지 않는다
    if (r.added?.length === 0) return { ok: false, error: `넣은 파일이 없어요.${skipped}` };
    if (r.depsOnly && r.added?.length) showToast(`빠져 있던 필수 모드 ${r.added.length}개를 넣었어요.${skipped}`);
    else showToast(more > 0 ? `${josa(`'${title}'`, '과/와')} 꼭 필요한 모드 ${more}개를 넣었어요.${skipped}` : `${josa(`'${title}'`, '을/를')} 넣었어요.${skipped}`);
    window.dispatchEvent(new CustomEvent<string>('mylauncher:inst-files', { detail: id }));
    return { ok: true };
  } catch (e) {
    return { ok: false, error: String(e) };
  }
}
