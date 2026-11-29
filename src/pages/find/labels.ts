// 찾기 화면(FindPage)이 쓰는 글자: 정렬 이름, Modrinth 분류 이름의 한국어, 검색 결과의 지원 버전 줄.
import { LOADERS, loaderLabel, type Hit } from '../instances/types';

export const TYPE_LABEL: Record<string, string> = { release: '정식', beta: '베타', alpha: '알파' };

export const SORTS = [
  { value: 'relevance', label: '관련 있는 순' },
  { value: 'downloads', label: '많이 받은 순' },
  { value: 'follows', label: '팔로워 많은 순' },
  { value: 'newest', label: '새로 나온 순' },
  { value: 'updated', label: '최근 업데이트 순' },
];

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
export const categoryLabel = (c: string) => CATEGORY_LABEL[c] ?? c;

const LOADER_IDS = new Set<string>(LOADERS.map((l) => l.id).filter((id) => id !== 'vanilla'));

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
