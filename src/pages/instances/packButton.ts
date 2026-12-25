// 모드팩 버전 표의 버튼 글자. "업데이트"는 지금보다 새것이고, 지금 쓰는 것만큼 안정된 버전에만 붙인다. (import 없음, 시험이 본다)
// 정식을 쓰면 정식만, 베타를 쓰면 정식·베타, 알파를 쓰면 모두. Rust packs/commands.rs pick_update("새 버전" 표시)와 같은 규칙.
const RISK: Record<string, number> = { release: 0, beta: 1, alpha: 2 };
const risk = (type: string | undefined) => RISK[type ?? 'release'] ?? 0;

// versions는 최신 순. currentId가 목록에 없으면 어느 것이 새것인지 몰라서 "새 버전"으로 알린 것(latest)에만 붙인다
interface Ver {
  id: string;
  type?: string;
  number?: string;
  mc?: string[];
}

// 적힌 게임 버전이 있는데 그 안에 지금 것(mc)이 없다. 안 적힌 것(빈 배열·빈 글자)은 다르다고 보지 않는다
export const otherGame = (list: string[] | undefined, mc: string) => Boolean(list?.some(Boolean)) && !list!.includes(mc);

// 번호의 첫 x.y.z. 알파·베타를 쓸 때 날짜만 새것인 더 낮은 버전(15.0.0-beta를 쓰는데 14.2.0)을 거른다. 번호를 못 읽으면 거르지 않는다
const core = (v: Ver) => /\d+(?:\.\d+)+/.exec(v.number ?? '')?.[0].split('.').map(Number);
function lower(a: Ver, b: Ver): boolean {
  const [x, y] = [core(a), core(b)];
  if (!x || !y) return false;
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) < (y[i] ?? 0);
  return false;
}

// mc를 주면 게임 버전이 바뀌는 줄은 업데이트라고 하지 않는다. n은 거르기 전 전체 목록의 번호
export function packButton(versions: Ver[], n: number, currentId: string | undefined, latest?: string, mc?: string): '업데이트' | '이 버전으로' {
  if (mc && otherGame(versions[n].mc, mc)) return '이 버전으로';
  const cur = versions.findIndex((v) => v.id === currentId);
  const up = cur < 0 ? versions[n].id === latest : n < cur && risk(versions[n].type) <= risk(versions[cur].type) && !(risk(versions[cur].type) > 0 && lower(versions[n], versions[cur]));
  return up ? '업데이트' : '이 버전으로';
}

// 찾기 필터에 맞는 버전들 (목록 순서 그대로). 로더가 안 적힌 버전은 로더로 거르지 않는다
export function fitVersions<V extends { mc: string[]; loaders?: string[] }>(list: V[], mc: string, loader: string): V[] {
  return list.filter((x) => (!mc || x.mc.includes(mc)) && (!loader || !x.loaders?.length || x.loaders.includes(loader)));
}

const LOADER_NAME: Record<string, string> = { vanilla: '바닐라', forge: 'Forge', neoforge: 'NeoForge', fabric: 'Fabric', quilt: 'Quilt' };

export interface PackChange {
  from?: string | null; // 지금 모드팩 버전 이름
  to?: string | null; // 고른 모드팩 버전 이름
  mcNow: string;
  mc?: string[]; // 고른 버전의 마인크래프트 버전 (모르면 없음)
  loaderNow: string;
  loaders?: string[]; // 고른 버전의 모드 로더 (모르면 없음)
}

// 모드팩 버전을 바꿀지 묻는 창의 글 (한 줄에 하나). josa는 lib/josa.ts의 것을 받는다
export function packChangeText(c: PackChange, josa: (word: string, pair: '으로/로') => string): string {
  const other = otherGame(c.mc, c.mcNow);
  const lines = [`지금 버전 ${c.from || '알 수 없음'} → 고른 버전 ${c.to || '새 버전'}`, `모드팩의 모드와 설정 파일이 고른 버전으로 바뀌어요.${other ? '' : ' 월드는 그대로 둬요.'}`];
  if (other) {
    lines.push(`마인크래프트 버전도 ${c.mcNow}에서 ${josa(c.mc!.filter(Boolean).join(', '), '으로/로')} 바뀌어요.`);
    lines.push('월드 파일은 건드리지 않지만, 바뀐 버전으로 열면 월드가 깨질 수 있어요. 먼저 월드를 백업해 두세요.');
  }
  // 아는 로더 이름만 본다 (CurseForge 목록에는 Client 같은 다른 말이 섞인다)
  const next = [...new Set((c.loaders ?? []).map((l) => l.toLowerCase()))].filter((l) => l in LOADER_NAME);
  if (next.length && !next.includes(c.loaderNow)) lines.push(`모드 로더도 ${LOADER_NAME[c.loaderNow] ?? c.loaderNow}에서 ${josa(next.map((l) => LOADER_NAME[l]).join(', '), '으로/로')} 바뀌어요.`);
  return lines.join('\n');
}

// 모드팩을 바꿀지 묻는 창에 덧붙이는 글: 버전을 고정한 모드는 그대로 둔다 (Rust packs/run.rs pack_guard)
export function pinnedNote(names: string[]): string {
  if (!names.length) return '';
  return `버전을 고정한 모드 ${names.length}개(${names.slice(0, 3).join(', ')}${names.length > 3 ? ' 등' : ''})는 그대로 둬요.`;
}
