// 두 사이트(Modrinth·CurseForge)에 같이 올라온 것을 하나로 합친다.
// 찾기 결과: 이름이 같고, 만든 사람이 같거나(한쪽이 다른 쪽의 앞부분이어도) 설명이 똑같으면 같은 것. 남는 쪽은 Modrinth, 다른 쪽은 alt에 담는다.
// 버전: 파일 지문(sha1)이 같으면 같은 버전. 지문이 없거나 다르면(모드팩은 .mrpack과 .zip이라 늘 다르다) 버전 번호·마인크래프트 버전·로더가 같고 올린 날이 가까울 때만.
// 애매하면 합치지 않는다 (잘못 합치는 것보다 두 줄로 보이는 편이 낫다).
import type { Found } from './useFindSearch';

export type Site = 'modrinth' | 'curseforge';

const norm = (s: string | null | undefined) =>
  (s ?? '')
    .replace(/\p{S}+/gu, '') // ™ 같은 기호 (NFKC가 ™를 tm으로 바꾸기 전에)
    .normalize('NFKC')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '');

const keyOf = (h: { provider: string; id: string }) => `${h.provider}:${h.id}`;
const isSite = (p: string): p is Site => p === 'modrinth' || p === 'curseforge';

export function sameProject(a: Found, b: Found): boolean {
  if (a.provider === b.provider || !isSite(a.provider) || !isSite(b.provider)) return false;
  const t = norm(a.title);
  if (!t || t !== norm(b.title)) return false;
  const x = norm(a.author);
  const y = norm(b.author);
  if (x.length >= 3 && y.length >= 3 && (x.startsWith(y) || y.startsWith(x))) return true;
  const d = norm(a.description);
  return d.length >= 20 && d === norm(b.description);
}

// 받은 수 (두 곳에 있으면 더한 값)
export const totalDownloads = (h: Found) => (h.downloads ?? 0) + (h.alt?.downloads ?? 0);

// 움직이는 그림일 수 있는 주소: .gif, 또는 CurseForge 큰 그림(.webp, 작은 그림 thumbnails는 멈춘 그림)
export function maybeAnimated(url: string | null | undefined): boolean {
  if (!url) return false;
  const path = url.split(/[?#]/)[0].toLowerCase();
  if (path.endsWith('.gif')) return true;
  return path.startsWith('https://media.forgecdn.net/avatars/') && !path.includes('/thumbnails/') && path.endsWith('.webp');
}

function combine(a: Found, b: Found): Found {
  const [main, other] = a.provider === 'modrinth' ? [a, b] : [b, a];
  // 그림은 Modrinth 것을 쓰되, 다른 쪽만 움직이는 그림이면 그쪽 (예: Prominence II는 CurseForge 로고만 움직인다)
  const icon = !maybeAnimated(main.icon) && maybeAnimated(other.icon) ? other.icon : main.icon;
  return { ...main, icon, mark: main.mark ?? other.mark, alt: { provider: other.provider as Site, id: other.id, downloads: other.downloads ?? 0 } };
}

// base 뒤에 incoming을 붙인다. 이미 있는 것과 같은 것이면 그 자리에서 합친다 (목록 순서는 처음 나온 자리).
export function mergeHits(base: Found[], incoming: Found[]): Found[] {
  const out = [...base];
  const seen = new Set(out.flatMap((h) => [keyOf(h), ...(h.alt ? [keyOf(h.alt)] : [])]));
  const byTitle = new Map<string, number[]>();
  const index = (n: number) => {
    const t = norm(out[n].title);
    byTitle.set(t, [...(byTitle.get(t) ?? []), n]);
  };
  out.forEach((_, n) => index(n));
  for (const h of incoming) {
    if (seen.has(keyOf(h))) continue;
    seen.add(keyOf(h));
    const n = (byTitle.get(norm(h.title)) ?? []).find((i) => !out[i].alt && sameProject(out[i], h));
    if (n === undefined) {
      out.push(h);
      index(out.length - 1);
    } else out[n] = combine(out[n], h);
  }
  return out;
}

// ---- 버전 ----
export interface SiteVersion {
  id: string;
  name: string;
  number: string;
  mc: string[];
  loaders?: string[];
  date: string;
  type: string;
  sha1?: string | null;
}
export type VersionRow<V extends SiteVersion> = Partial<Record<Site, V>>;

const MOD_LOADERS = ['forge', 'neoforge', 'fabric', 'quilt'];
const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// 버전 번호의 알맹이: 마인크래프트 버전을 빼고 남은 첫 숫자.숫자 (+ beta·rc 같은 꼬리). 없으면 ''
export function versionCore(v: SiteVersion): string {
  let s = ` ${v.number || v.name} `;
  for (const mc of [...v.mc].sort((a, b) => b.length - a.length)) s = s.replace(new RegExp(`(?<![\\d.])${escape(mc)}(?![\\d])`, 'g'), ' ');
  const m = s.match(/(?<![\d.])v?(\d+(?:\.\d+)+)(?:[-+_. ]?(alpha|beta|pre|rc|snapshot)[-_.]?(\d*))?/i);
  if (!m) return '';
  return [m[1], m[2]?.toLowerCase(), m[3]].filter(Boolean).join('-');
}

const loadersOf = (v: SiteVersion) => (v.loaders ?? []).map((l) => l.toLowerCase()).filter((l) => MOD_LOADERS.includes(l));
const overlap = (a: string[], b: string[]) => a.some((x) => b.includes(x));
const time = (v: SiteVersion) => Date.parse(v.date) || 0;
const DAYS = 7 * 24 * 3600 * 1000;

function looksSame(a: SiteVersion, b: SiteVersion): boolean {
  const c = versionCore(a);
  if (!c || c !== versionCore(b)) return false;
  if (a.mc.length && b.mc.length && !overlap(a.mc, b.mc)) return false;
  const la = loadersOf(a);
  const lb = loadersOf(b);
  if (la.length && lb.length && !overlap(la, lb)) return false;
  return Math.abs(time(a) - time(b)) <= DAYS;
}

// 두 곳의 버전 목록을 한 목록으로 (새것부터). 같은 버전이면 한 줄에 둘 다 담는다.
export function mergeVersions<V extends SiteVersion>(lists: Partial<Record<Site, V[]>>): VersionRow<V>[] {
  const mr = lists.modrinth ?? [];
  const cf = lists.curseforge ?? [];
  const rows: VersionRow<V>[] = [];
  const used = new Set<V>();
  const cfBySha = new Map(cf.filter((v) => v.sha1).map((v) => [v.sha1!.toLowerCase(), v]));
  const left: V[] = [];
  for (const m of mr) {
    const c = m.sha1 ? cfBySha.get(m.sha1.toLowerCase()) : undefined;
    if (c && !used.has(c)) {
      used.add(c);
      rows.push({ modrinth: m, curseforge: c });
    } else left.push(m);
  }
  for (const m of left) {
    const cands = cf.filter((c) => !used.has(c) && looksSame(m, c));
    const c = cands.sort((a, b) => Math.abs(time(a) - time(m)) - Math.abs(time(b) - time(m)))[0];
    if (c) used.add(c);
    rows.push(c ? { modrinth: m, curseforge: c } : { modrinth: m });
  }
  for (const c of cf) if (!used.has(c)) rows.push({ curseforge: c });
  const newest = (r: VersionRow<V>) => Math.max(r.modrinth ? time(r.modrinth) : 0, r.curseforge ? time(r.curseforge) : 0);
  return rows.sort((a, b) => newest(b) - newest(a));
}
