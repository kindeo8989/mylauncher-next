// 콘텐츠(모드·리소스 팩·셰이더 팩·월드)의 종류와 이름. 설치된 목록(ContentView)과 받기 화면(ContentMarket)이 같이 쓴다.
import { loaderLabel, type InstMod, type Instance } from './types';

export type ContentKind = 'mods' | 'resourcepacks' | 'shaderpacks' | 'worlds';
export type MarketKind = Exclude<ContentKind, 'worlds'>;

export const WORD: Record<ContentKind, { noun: string; obj: string; empty: string }> = {
  mods: { noun: '모드', obj: '모드를', empty: '아직 모드가 없어요' },
  resourcepacks: { noun: '리소스 팩', obj: '리소스 팩을', empty: '아직 리소스 팩이 없어요' },
  shaderpacks: { noun: '셰이더 팩', obj: '셰이더 팩을', empty: '아직 셰이더 팩이 없어요' },
  worlds: { noun: '월드', obj: '월드를', empty: '아직 월드가 없어요' },
};

// 받기를 쓸 수 있는가: 월드는 없음, 모드는 서버가 정하지 않고 모드 로더가 있을 때만
export const marketOk = (inst: Instance, kind: ContentKind) => kind !== 'worlds' && !(kind === 'mods' && (Boolean(inst.managed) || inst.loader === 'vanilla'));

// 'mods:market' → 'mods' (받기 화면이 아니면 null)
export function marketKind(tab: string): MarketKind | null {
  const [kind, inner] = tab.split(':');
  return inner === 'market' && (kind === 'mods' || kind === 'resourcepacks' || kind === 'shaderpacks') ? kind : null;
}

// 받을 것이 맞아야 하는 조건: 모드는 로더도 본다
export const fitLine = (inst: Instance, kind: ContentKind) => `마인크래프트 ${inst.mcVersion}${kind === 'mods' ? ` · ${loaderLabel(inst.loader)}` : ''}`;

// 이름 비교용: 'Cloth Config v15'와 'Cloth Config API'를 같은 것으로 본다 (API·Mod·버전 꼬리를 뗀다).
// 꼬리를 떼고 남는 게 없으면('Fabric API') 이름 전체로 비교한다
export const nameKey = (name: string) =>
  name
    .toLowerCase()
    .split(/[^a-z0-9가-힣]+/)
    .filter((w) => w && !/^(api|mod|mods|fabric|forge|neoforge|quilt|v?\d[\w.]*)$/.test(w))
    .join('') || name.toLowerCase();

export const modName = (m: InstMod) => m.name || m.file.replace(/\.disabled$/i, '').replace(/\.jar$/i, '');
