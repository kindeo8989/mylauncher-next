// 모드팩 버전 표의 버튼 글자. "업데이트"는 지금보다 새것이고, 지금 쓰는 것만큼 안정된 버전에만 붙인다. (import 없음, 시험이 본다)
// 정식을 쓰면 정식만, 베타를 쓰면 정식·베타, 알파를 쓰면 모두. Rust packs/commands.rs pick_update("새 버전" 표시)와 같은 규칙.
const RISK: Record<string, number> = { release: 0, beta: 1, alpha: 2 };
const risk = (type: string | undefined) => RISK[type ?? 'release'] ?? 0;

// versions는 최신 순. currentId가 목록에 없으면 어느 것이 새것인지 몰라서 "새 버전"으로 알린 것(latest)에만 붙인다
interface Ver {
  id: string;
  type?: string;
  number?: string;
}

// 번호의 첫 x.y.z. 알파·베타를 쓸 때 날짜만 새것인 더 낮은 버전(15.0.0-beta를 쓰는데 14.2.0)을 거른다. 번호를 못 읽으면 거르지 않는다
const core = (v: Ver) => /\d+(?:\.\d+)+/.exec(v.number ?? '')?.[0].split('.').map(Number);
function lower(a: Ver, b: Ver): boolean {
  const [x, y] = [core(a), core(b)];
  if (!x || !y) return false;
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) < (y[i] ?? 0);
  return false;
}

export function packButton(versions: Ver[], n: number, currentId: string | undefined, latest?: string): '업데이트' | '이 버전으로' {
  const cur = versions.findIndex((v) => v.id === currentId);
  const up = cur < 0 ? versions[n].id === latest : n < cur && risk(versions[n].type) <= risk(versions[cur].type) && !(risk(versions[cur].type) > 0 && lower(versions[n], versions[cur]));
  return up ? '업데이트' : '이 버전으로';
}

// 모드팩을 바꿀지 묻는 창에 덧붙이는 글: 버전을 고정한 모드는 그대로 둔다 (Rust packs/run.rs pack_guard)
export function pinnedNote(names: string[]): string {
  if (!names.length) return '';
  return `버전을 고정한 모드 ${names.length}개(${names.slice(0, 3).join(', ')}${names.length > 3 ? ' 등' : ''})는 그대로 둬요.`;
}
