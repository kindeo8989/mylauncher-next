// 찾기 화면(FindPage)이 쓰는 글자: 정렬 이름, Modrinth 분류 이름의 한국어, 검색 결과의 지원 버전 줄.
import { LOADERS, loaderLabel, type Hit } from '../instances/types';

export const TYPE_LABEL: Record<string, string> = { release: '정식', beta: '베타', alpha: '알파' };

// only: 그 곳에서만 쓸 수 있는 정렬 (CurseForge 앱의 정렬 목록을 따랐다)
const SORTS: { value: string; label: string; only?: 'modrinth' | 'curseforge' }[] = [
  { value: 'relevance', label: '관련 있는 순' },
  { value: 'popularity', label: '인기 순', only: 'curseforge' },
  { value: 'follows', label: '팔로워 많은 순', only: 'modrinth' },
  { value: 'updated', label: '최근 업데이트 순' },
  { value: 'newest', label: '새로 나온 순' },
  { value: 'downloads', label: '많이 받은 순' },
  { value: 'category', label: '분류 순', only: 'curseforge' },
  { value: 'gameversion', label: '게임 버전 순', only: 'curseforge' },
  { value: 'name', label: '이름 순', only: 'curseforge' },
  { value: 'author', label: '만든 사람 순', only: 'curseforge' },
];

// 받을 곳이 모두면 전부 보이고, 한 곳만 되는 정렬은 목록에서 그 곳 로고로 알린다. 한 곳만 고르면 그 곳에서 되는 것만.
export const sortsFor = (source: string) => SORTS.filter((s) => source === 'all' || !s.only || s.only === source);
export const sortOk = (sort: string, source: string) => sortsFor(source).some((s) => s.value === sort);
// 모두에서 한 곳만 되는 정렬을 고르면 그 곳에서만 찾는다 (다른 곳 결과를 섞으면 순서가 맞지 않는다)
export const sortFrom = <T extends string>(sort: string, from: T[]): T[] => {
  const only = SORTS.find((s) => s.value === sort)?.only;
  return only ? from.filter((p) => p === only) : from;
};

// Modrinth 분류 이름의 한국어 (없는 것은 영문 그대로 보여 준다)
const CATEGORY_LABEL: Record<string, string> = {
  adventure: '모험',
  cursed: '엉뚱한',
  decoration: '장식',
  economy: '경제',
  equipment: '장비',
  food: '음식',
  'game-mechanics': '게임 규칙',
  library: '라이브러리',
  magic: '마법',
  management: '관리',
  minigame: '미니게임',
  mobs: '몹',
  optimization: '최적화',
  social: '소셜',
  storage: '저장',
  technology: '기술',
  transportation: '운송',
  utility: '유틸리티',
  worldgen: '월드 생성',
  audio: '소리',
  blocks: '블록',
  combat: '전투',
  entities: '엔티티',
  environment: '환경',
  fonts: '글꼴',
  gui: '화면(GUI)',
  items: '아이템',
  locale: '언어',
  modded: '모드 지원',
  models: '모델',
  realistic: '사실적',
  simplistic: '단순한',
  themed: '테마',
  tweaks: '개선',
  'vanilla-like': '바닐라 느낌',
  cartoon: '카툰',
  fantasy: '판타지',
  foliage: '식물',
  'path-tracing': '패스 트레이싱',
  pbr: 'PBR',
  potato: '저사양',
  low: '낮은 사양',
  medium: '중간 사양',
  high: '높은 사양',
  reflections: '반사',
  'semi-realistic': '준사실적',
  screenshot: '스크린샷용',
  'core-shaders': '코어 셰이더',
  challenging: '도전적',
  'kitchen-sink': '종합',
  lightweight: '경량',
  multiplayer: '멀티플레이',
  quests: '퀘스트',
  atmosphere: '대기',
  bloom: '블룸',
  'colored-lighting': '색깔 조명',
  shadows: '그림자',
};
// CurseForge 분류 이름의 한국어 (모드팩 · 모드 · 리소스 팩 · 셰이더 팩)
const CF_LABEL: Record<string, string> = {
  Tech: '기술',
  Magic: '마법',
  'Sci-Fi': 'SF',
  'Adventure and RPG': '모험·RPG',
  Exploration: '탐험',
  'Mini Game': '미니게임',
  Quests: '퀘스트',
  Hardcore: '하드코어',
  'Map Based': '맵 기반',
  'Small / Light': '가벼움',
  'Extra Large': '아주 큼',
  'Combat / PvP': '전투·PvP',
  Multiplayer: '멀티플레이',
  Skyblock: '스카이블록',
  'Vanilla+': '바닐라+',
  Horror: '공포',
  'FTB Official Pack': 'FTB 공식',
  Expert: '고난도',
  // 모드
  'World Gen': '월드 생성',
  Biomes: '바이옴',
  'Ores and Resources': '광석·자원',
  Structures: '구조물',
  Dimensions: '차원',
  Mobs: '몹',
  Technology: '기술',
  Processing: '가공',
  'Player Transport': '이동 수단',
  'Energy, Fluid, and Item Transport': '에너지·액체·물건 운반',
  Food: '음식',
  Farming: '농사',
  Energy: '에너지',
  Genetics: '유전',
  Automation: '자동화',
  Storage: '저장',
  Redstone: '레드스톤',
  'API and Library': '라이브러리',
  Cosmetic: '꾸미기',
  'Armor, Tools, and Weapons': '갑옷·도구·무기',
  'Server Utility': '서버 도구',
  'Map and Information': '지도·정보',
  Miscellaneous: '기타',
  Addons: '애드온',
  'Twitch Integration': 'Twitch 연동',
  'Utility & QoL': '유틸리티·편의',
  Education: '교육',
  Performance: '성능',
  'Bug Fixes': '버그 수정',
  // 리소스 팩 · 셰이더 팩
  Traditional: '전통',
  Steampunk: '스팀펑크',
  Photorealistic: '실사',
  Modern: '현대',
  Medieval: '중세',
  Animated: '움직임',
  'Mod Support': '모드 지원',
  'Font Packs': '글꼴',
  'Data Packs': '데이터 팩',
  Realistic: '사실적',
  Fantasy: '판타지',
  Vanilla: '바닐라',
};
export const categoryLabel = (c: string) => CATEGORY_LABEL[c] ?? CF_LABEL[c] ?? c;
// 검색 결과 줄의 분류 꼬리표 (모드 로더·셰이더 로더 이름은 뺀다)
export const rawTags = (tags: string[] | undefined) => (tags ?? []).filter((t) => !LOADER_IDS.has(t) && !OTHER_LOADERS.has(t));
export const hitTags = (h: Hit) => rawTags(h.tags).map(categoryLabel);

const LOADER_IDS = new Set<string>(LOADERS.map((l) => l.id).filter((id) => id !== 'vanilla'));
const OTHER_LOADERS = new Set(['babric', 'bta-babric', 'java-agent', 'legacy-fabric', 'liteloader', 'modloader', 'nilloader', 'ornithe', 'rift', 'minecraft', 'datapack', 'iris', 'optifine', 'canvas', 'vanilla', 'mrpack', 'paper', 'purpur', 'folia', 'spigot', 'bukkit', 'sponge', 'velocity', 'bungeecord', 'waterfall']);

// 검색 결과 줄에 보일 "MC 1.20.1–1.21.1 · Forge, Fabric". 정식 버전 번호(숫자.숫자…)만 골라 가장 낮은 것과 높은 것을 쓴다.
const cmpMc = (a: string, b: string) => {
  const x = a.split('.').map(Number);
  const y = b.split('.').map(Number);
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
  return 0;
};
export function hitVersionLine(h: Hit): string {
  const mc = (h.mc ?? []).filter((v) => /^\d+(\.\d+)+$/.test(v)).sort(cmpMc);
  const loaders = (h.loaders ?? []).filter((l) => LOADER_IDS.has(l)).map(loaderLabel);
  const parts = [mc.length ? `MC ${mc[0]}${mc.length > 1 ? `–${mc[mc.length - 1]}` : ''}` : '', loaders.join(', ')].filter(Boolean);
  return parts.join(' · ');
}
