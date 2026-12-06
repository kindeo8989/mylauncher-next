// server.properties에서 화면에 보일 설정: 한국어 이름·설명·종류·기본값을 이 한 곳에 둔다.
// 목록에 없는 키는 "고급"에 원래 글자 그대로 보인다. server-port는 서버 설정의 포트로만 바꾼다 (Rust props.rs의 검사와 같이 고친다).

export type Kind = 'bool' | 'select' | 'int' | 'text';

export interface Rule {
  key: string;
  label: string;
  desc?: string;
  kind: Kind;
  def: string;
  options?: { value: string; label: string }[];
  min?: number;
  max?: number;
}

export interface Group {
  id: string;
  title: string;
  rules: Rule[];
}

export const GROUPS: Group[] = [
  {
    id: 'game',
    title: '게임',
    rules: [
      {
        key: 'difficulty',
        label: '난이도',
        kind: 'select',
        def: 'easy',
        options: [
          { value: 'peaceful', label: '평화로움' },
          { value: 'easy', label: '쉬움' },
          { value: 'normal', label: '보통' },
          { value: 'hard', label: '어려움' },
        ],
      },
      {
        key: 'gamemode',
        label: '게임 모드',
        desc: '새로 들어온 사람의 기본 게임 모드예요.',
        kind: 'select',
        def: 'survival',
        options: [
          { value: 'survival', label: '서바이벌' },
          { value: 'creative', label: '크리에이티브' },
          { value: 'adventure', label: '모험' },
          { value: 'spectator', label: '관전' },
        ],
      },
      { key: 'force-gamemode', label: '게임 모드 강제', desc: '들어올 때마다 위의 기본 게임 모드로 바꿔요.', kind: 'bool', def: 'false' },
      { key: 'hardcore', label: '하드코어', desc: '죽으면 관전 모드가 돼요.', kind: 'bool', def: 'false' },
      { key: 'pvp', label: '플레이어끼리 싸우기 (PvP)', kind: 'bool', def: 'true' },
      { key: 'spawn-protection', label: '시작 지점 보호 반경', desc: '이 칸 수 안에서는 관리자가 아니면 블록을 못 부숴요. 0이면 끕니다.', kind: 'int', def: '16', min: 0, max: 1000 },
      { key: 'allow-flight', label: '날기 허용', desc: '모드로 날 수 있게 할 때 켜 주세요. 꺼져 있으면 날다가 쫓겨날 수 있어요.', kind: 'bool', def: 'false' },
    ],
  },
  {
    id: 'world',
    title: '월드',
    rules: [
      { key: 'level-name', label: '월드 폴더 이름', desc: '바꾸면 새 월드가 만들어져요. 지금 월드는 폴더에 그대로 남아요.', kind: 'text', def: 'world' },
      { key: 'level-seed', label: '시드', desc: '새 월드를 만들 때만 쓰여요. 비워 두면 무작위예요.', kind: 'text', def: '' },
      {
        key: 'level-type',
        label: '월드 종류',
        kind: 'select',
        def: 'minecraft:normal',
        options: [
          { value: 'minecraft:normal', label: '일반' },
          { value: 'minecraft:flat', label: '완전 평지' },
          { value: 'minecraft:large_biomes', label: '거대 생물 군계' },
          { value: 'minecraft:amplified', label: '대지형' },
        ],
      },
      { key: 'generate-structures', label: '구조물 만들기', desc: '마을·요새 같은 구조물이에요.', kind: 'bool', def: 'true' },
      { key: 'view-distance', label: '시야 거리', desc: '클수록 멀리 보이지만 서버가 무거워져요.', kind: 'int', def: '10', min: 2, max: 32 },
      { key: 'simulation-distance', label: '시뮬레이션 거리', desc: '작물·몬스터가 움직이는 범위예요.', kind: 'int', def: '10', min: 2, max: 32 },
      { key: 'allow-nether', label: '네더 허용', kind: 'bool', def: 'true' },
    ],
  },
  {
    id: 'join',
    title: '접속',
    rules: [
      { key: 'max-players', label: '최대 인원', kind: 'int', def: '20', min: 1, max: 100000 },
      { key: 'online-mode', label: '정품 계정만 허용', desc: '끄면 누구나 다른 사람 이름으로 들어올 수 있어요. 정품 확인이 안 되는 서버(오프라인)에서만 끄세요.', kind: 'bool', def: 'true' },
      { key: 'white-list', label: '화이트리스트', desc: '켜면 플레이어 칸의 화이트리스트에 있는 사람만 들어와요.', kind: 'bool', def: 'false' },
      { key: 'enforce-whitelist', label: '화이트리스트 바로 적용', desc: '목록을 바꾸면 이미 들어온 사람도 바로 내보내요.', kind: 'bool', def: 'false' },
      { key: 'motd', label: '서버 소개 글', desc: '멀티플레이 목록에 보이는 글이에요.', kind: 'text', def: 'A Minecraft Server' },
    ],
  },
  {
    id: 'etc',
    title: '기타',
    rules: [
      { key: 'enable-command-block', label: '명령 블록', kind: 'bool', def: 'false' },
      { key: 'spawn-monsters', label: '몬스터 나타나기', kind: 'bool', def: 'true' },
      { key: 'spawn-animals', label: '동물 나타나기', kind: 'bool', def: 'true' },
      { key: 'spawn-npcs', label: '마을 주민 나타나기', kind: 'bool', def: 'true' },
    ],
  },
];

export const KNOWN = new Set(GROUPS.flatMap((g) => g.rules.map((r) => r.key)));
// 화면에 보이지 않는 키: 포트(서버 설정에서), 비밀번호·열쇠가 들어 있는 것
export const HIDDEN = (key: string) => key === 'server-port' || /password|secret|token/i.test(key);

// 값이 올바른지 (틀리면 이유). Rust가 한 번 더 검사한다.
export function checkValue(rule: Rule, value: string): string | null {
  if (rule.kind === 'int') {
    if (!/^\d+$/.test(value)) return '숫자를 적어 주세요.';
    const n = Number(value);
    if (rule.min != null && n < rule.min) return `${rule.min} 이상이어야 해요.`;
    if (rule.max != null && n > rule.max) return `${rule.max} 이하여야 해요.`;
  }
  if (rule.kind === 'text' && (value.includes('\n') || value.length > 500)) return '글이 너무 길어요.';
  return null;
}
