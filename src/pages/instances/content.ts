// 콘텐츠(모드·리소스 팩·셰이더 팩·월드)의 종류와 이름. 설치된 목록(ContentView)과 받기 화면(ContentMarket)이 같이 쓴다.
import { compareVersions, parseVersionText } from '../../lib/version';
import { isPluginLoader, loaderLabel, type InstMod, type Instance, type ModUpdate } from './types';

export type ContentKind = 'mods' | 'resourcepacks' | 'shaderpacks' | 'worlds';
export type MarketKind = Exclude<ContentKind, 'worlds'>;

const WORD: Record<FindKind, { noun: string; obj: string; empty: string }> = {
  mods: { noun: '모드', obj: '모드를', empty: '아직 모드가 없어요' },
  resourcepacks: { noun: '리소스 팩', obj: '리소스 팩을', empty: '아직 리소스 팩이 없어요' },
  shaderpacks: { noun: '셰이더 팩', obj: '셰이더 팩을', empty: '아직 셰이더 팩이 없어요' },
  worlds: { noun: '월드', obj: '월드를', empty: '아직 월드가 없어요' },
  datapacks: { noun: '데이터 팩', obj: '데이터 팩을', empty: '아직 데이터 팩이 없어요' },
};

// 서버 종류에 따른 이름: 플러그인 서버(Paper 등)의 "모드"는 "플러그인"이다
export const wordOf = (inst: Instance, kind: FindKind) => (kind === 'mods' && isPluginLoader(inst.loader) ? { noun: '플러그인', obj: '플러그인을', empty: '아직 플러그인이 없어요' } : WORD[kind]);

// 받기를 쓸 수 있는가: 월드는 없음, 모드는 서버가 정하지 않고 모드 로더가 있을 때만
export const marketOk = (inst: Instance, kind: ContentKind) => kind !== 'worlds' && !(kind === 'mods' && (Boolean(inst.managed) || inst.loader === 'vanilla'));

// 'mods:market' → 'mods' (받기 화면이 아니면 null)
export function marketKind(tab: string): MarketKind | null {
  const [kind, inner] = tab.split(':');
  return inner === 'market' && (kind === 'mods' || kind === 'resourcepacks' || kind === 'shaderpacks') ? kind : null;
}

// 받을 것이 맞아야 하는 조건: 모드는 로더도 본다
export const fitLine = (inst: Instance, kind: ContentKind | FindKind) => `마인크래프트 ${inst.mcVersion}${kind === 'mods' ? ` · ${loaderLabel(inst.loader)}` : ''}`;

// 이름 비교용: 'Cloth Config v15'와 'Cloth Config API'를 같은 것으로 본다 (API·Mod·버전 꼬리를 뗀다).
// 꼬리를 떼고 남는 게 없으면('Fabric API') 이름 전체로 비교한다
export const nameKey = (name: string) =>
  name
    .toLowerCase()
    .split(/[^a-z0-9가-힣]+/)
    .filter((w) => w && !/^(api|mod|mods|fabric|forge|neoforge|quilt|v?\d[\w.]*)$/.test(w))
    .join('') || name.toLowerCase();

// 찾은 것이 이미 들어 있는가. 사이트의 프로젝트 번호를 알면 번호로만 비교하고, 그 사이트의 번호를 모르는 것만 이름으로 본다
export interface HaveItem {
  names: string[];
  ids: Partial<Record<string, string>>; // 사이트 → 프로젝트 번호
}
export function alreadyHave(title: string, sites: { provider: string; id: string }[], items: HaveItem[]): boolean {
  const key = nameKey(title);
  return items.some((it) => {
    const known = sites.filter((s) => it.ids[s.provider]);
    return known.length ? known.some((s) => it.ids[s.provider] === s.id) : it.names.some((n) => nameKey(n) === key);
  });
}

// 켜기·끄기는 파일 이름 끝의 .disabled만 바꾼다. 같은 파일로 보고 인터넷 정보를 다시 묻지 않는다
// (스위치를 여러 번 눌러도 모드 정보 찾기가 매번 다시 돌지 않게)
export const sameFile = (key: string) => key.replace(/\.disabled$/i, '');
export function onlineOf<T>(online: Record<string, T>, key: string): T | undefined {
  return online[key] ?? online[sameFile(key)] ?? online[sameFile(key) + '.disabled'];
}

// 업데이트 확인 결과를 지금 파일 이름으로 찾게 한다: 확인한 뒤 모드를 켜거나 끄면 이름이 바뀐다. 이제 없는 파일(지운 모드)은 뺀다
export function updatesByFile(found: ModUpdate[], files: string[]): Record<string, ModUpdate> {
  const have = new Set(files);
  const out: Record<string, ModUpdate> = {};
  for (const u of found) {
    const base = sameFile(u.file);
    const now = [u.file, base, base + '.disabled'].find((f) => have.has(f));
    if (now && !out[now]) out[now] = u;
  }
  return out;
}

export const modName = (m: InstMod) => m.name || m.file.replace(/\.disabled$/i, '').replace(/\.jar$/i, '');

// 모드 로더 이름들 (Quilt는 Fabric 모드도 쓴다). Rust modrinth_find::loaders_of와 같은 규칙. 로더가 없는 바닐라는 빈 목록.
export const loadersOf = (loader: string): string[] =>
  loader === 'quilt' ? ['quilt', 'fabric'] : loader === 'paper' ? ['paper', 'spigot', 'bukkit'] : loader === 'purpur' ? ['purpur', 'paper', 'spigot', 'bukkit'] : loader === 'spigot' ? ['spigot', 'bukkit'] : loader === 'craftbukkit' ? ['bukkit'] : ['forge', 'neoforge', 'fabric', 'folia'].includes(loader) ? [loader] : [];

// 이 버전(파일)이 인스턴스에 맞는가: 마인크래프트 버전이 같고, 모드는 모드 로더도 맞아야 한다
export const versionFits = (v: { mc: string[]; loaders?: string[] }, inst: Instance, kind: ContentKind | FindKind) =>
  v.mc.includes(inst.mcVersion) && (kind !== 'mods' || (v.loaders ?? []).some((l) => loadersOf(inst.loader).includes(l)));

// 찾기 화면에서 찾을 수 있는 종류: 인스턴스에 넣는 것(모드·리소스 팩·셰이더 팩)에 더해 데이터 팩(고른 월드에 넣는다)과 월드(saves에 넣는다, CurseForge만)
export type FindKind = MarketKind | 'datapacks' | 'worlds';
export const findNoun = (kind: FindKind) => (kind === 'datapacks' ? '데이터 팩' : WORD[kind].noun);

// ---- 월드 받기의 버전 규칙 (Rust mods/finder/curseforge_find.rs의 world_version_ok와 같은 규칙) ----
// 월드의 마인크래프트 버전 = 파일에 적힌 버전 중 가장 새 정식 버전. 모르면 null.
export const worldMcOf = (mc: string[]): string | null =>
  mc
    .map(parseVersionText)
    .filter((v): v is string => Boolean(v))
    .sort((a, b) => compareVersions(b, a))[0] ?? null;
// 같은 버전 · 인스턴스가 더 새 버전(넣을 수 있지만 확인을 받는다) · 인스턴스가 더 옛 버전(막는다) · 알 수 없음(경고하고 넣을 수 있다)
export type WorldFit = 'same' | 'newer' | 'older' | 'unknown';
export function worldFit(worldMc: string | null, instMc: string): WorldFit {
  if (!worldMc || !parseVersionText(instMc)) return 'unknown';
  const c = compareVersions(instMc, worldMc);
  return c === 0 ? 'same' : c > 0 ? 'newer' : 'older';
}
