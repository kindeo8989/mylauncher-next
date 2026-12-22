// 위쪽 메뉴(홈·인스턴스·서버·찾기·소식)의 순서와 숨김 계산. 순수 함수만 (시험: tests/navLayout.test.mts).
// 홈은 늘 맨 앞에 보이고, 설정(톱니)·빠른 찾기·계정은 이 줄이 아니라서 숨길 수 없다. 숨긴 화면도 빠른 찾기(Ctrl+K)로는 간다.
// 저장은 localStorage 'navLayout' (JSON). 저장소는 lib/settings/navStore.ts가 맡는다.

export const NAV_HOME = 'home';
export const NAV_MOVABLE = ['instances', 'servers', 'find', 'news'] as const; // 순서를 바꾸거나 숨길 수 있는 화면 (기본 순서)
export type NavPage = typeof NAV_HOME | (typeof NAV_MOVABLE)[number];
export interface NavLayout {
  order: (typeof NAV_MOVABLE)[number][]; // 홈 뒤의 순서 (4개 모두, 겹침 없이)
  hidden: (typeof NAV_MOVABLE)[number][]; // 숨긴 것
}

export const DEFAULT_NAV: NavLayout = { order: [...NAV_MOVABLE], hidden: [] };

type Movable = (typeof NAV_MOVABLE)[number];
const isMovable = (v: unknown): v is Movable => typeof v === 'string' && (NAV_MOVABLE as readonly string[]).includes(v);

// 저장된 글(JSON) 또는 바깥 값을 정해진 모양으로 고친다. 모르는 이름은 버리고, 빠진 것은 기본 자리 뒤에 붙인다. 망가졌으면 기본
export function cleanNav(raw: unknown): NavLayout {
  let v: unknown = raw;
  if (typeof raw === 'string') {
    try {
      v = JSON.parse(raw);
    } catch {
      return { order: [...DEFAULT_NAV.order], hidden: [] };
    }
  }
  if (!v || typeof v !== 'object') return { order: [...DEFAULT_NAV.order], hidden: [] };
  const o = v as { order?: unknown; hidden?: unknown };
  const order: Movable[] = [];
  if (Array.isArray(o.order)) for (const p of o.order) if (isMovable(p) && !order.includes(p)) order.push(p);
  for (const p of NAV_MOVABLE) if (!order.includes(p)) order.push(p);
  const hidden: Movable[] = [];
  if (Array.isArray(o.hidden)) for (const p of o.hidden) if (isMovable(p) && !hidden.includes(p)) hidden.push(p);
  return { order, hidden };
}

export const isDefaultNav = (n: NavLayout) => n.hidden.length === 0 && n.order.every((p, i) => p === NAV_MOVABLE[i]);

// 메뉴 줄에 그릴 순서: 홈 + 보이는 것. off: 지금 쓰지 않아서 아예 없는 화면 (만든 서버가 없을 때의 'servers')
export const visibleNav = (n: NavLayout, off: readonly NavPage[] = []): NavPage[] => [NAV_HOME, ...n.order.filter((p) => !n.hidden.includes(p) && !off.includes(p))];

// 한 칸 위(-1)·아래(+1)로. 끝이면 그대로. off에 있는 화면은 목록에 안 보이므로 건너뛴다
export function moveNav(n: NavLayout, page: Movable, dir: -1 | 1, off: readonly NavPage[] = []): NavLayout {
  const i = n.order.indexOf(page);
  let j = i + dir;
  while (off.includes(n.order[j])) j += dir;
  if (i < 0 || j < 0 || j >= n.order.length) return n;
  const order = n.order.slice();
  [order[i], order[j]] = [order[j], order[i]];
  return { ...n, order };
}

// 보이기·숨기기. 하나도 안 보이게 하지는 않는다 (홈만 남으면 어디로 가는지 알기 어렵다): 마지막 하나는 못 숨긴다
export function setNavHidden(n: NavLayout, page: Movable, hide: boolean): NavLayout {
  const has = n.hidden.includes(page);
  if (hide === has) return n;
  if (hide) return n.order.length - n.hidden.length <= 1 ? n : { ...n, hidden: [...n.hidden, page] };
  return { ...n, hidden: n.hidden.filter((p) => p !== page) };
}
