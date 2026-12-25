import { compareVersions } from '../../lib/version';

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
  since?: string; // 이 마인크래프트 버전부터 있는 설정
  until?: string; // 이 버전부터는 없는 설정
}

export interface Group {
  id: string;
  title: string;
  rules: Rule[];
}

// 묶음과 순서는 GDLauncher의 서버 속성 화면을 따랐다. since·until은 이 마인크래프트 버전부터·전까지만 보인다는 뜻.
const PERM_LEVELS = [
  { value: '1', label: '1 - 보호 지점 무시' },
  { value: '2', label: '2 - 치트·명령 블록' },
  { value: '3', label: '3 - 차단·관리자 지정' },
  { value: '4', label: '4 - 모든 권한' },
];

export const GROUPS: Group[] = [
  {
    id: 'game',
    title: '게임',
    rules: [
      {
        key: 'difficulty',
        label: '난이도',
        desc: '서버의 난이도예요. 평화로움이면 적대 몹이 나오지 않아요.',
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
        desc: '새로 들어온 사람의 기본 게임 모드예요',
        kind: 'select',
        def: 'survival',
        options: [
          { value: 'survival', label: '서바이벌' },
          { value: 'creative', label: '크리에이티브' },
          { value: 'adventure', label: '모험' },
          { value: 'spectator', label: '관전' },
        ],
      },
      { key: 'force-gamemode', label: '게임 모드 강제', desc: '들어올 때마다 위의 기본 게임 모드로 바꿔요', kind: 'bool', def: 'false', since: '1.2' },
      { key: 'hardcore', label: '하드코어', desc: '난이도가 어려움으로 고정되고, 죽으면 관전 모드가 돼요. 월드를 만든 뒤에 바꿔도 이미 만든 월드에는 적용되지 않아요.', kind: 'bool', def: 'false' },
      { key: 'pvp', label: '플레이어끼리 싸우기 (PvP)', desc: '끄면 플레이어끼리는 피해를 줄 수 없어요', kind: 'bool', def: 'true' },
      { key: 'spawn-protection', label: '시작 지점 보호 반경', desc: '이 칸 수 안에서는 관리자가 아니면 블록을 못 부숴요. 0이면 꺼져요.', kind: 'int', def: '16', min: 0, max: 1000 },
      { key: 'enable-command-block', label: '명령 블록', desc: '켜도 명령 블록은 관리자만 쓸 수 있어요', kind: 'bool', def: 'false', since: '1.4.2' },
      { key: 'spawn-monsters', label: '몬스터 나타나기', desc: '난이도가 평화로움이면 꺼져 있는 것과 같아요', kind: 'bool', def: 'true' },
      { key: 'spawn-animals', label: '동물 나타나기', kind: 'bool', def: 'true' },
      { key: 'spawn-npcs', label: '마을 주민 나타나기', kind: 'bool', def: 'true', since: '1.3' },
      { key: 'allow-flight', label: '날기 허용', desc: '모드로 날 수 있게 할 때 켜 주세요. 꺼져 있으면 날다가 쫓겨날 수 있어요.', kind: 'bool', def: 'false' },
      { key: 'allow-nether', label: '네더 허용', desc: '끄면 네더 포털이 작동하지 않아요', kind: 'bool', def: 'true' },
      { key: 'player-idle-timeout', label: '자리 비움 제한 시간', desc: '움직이지 않은 지 이 분이 지나면 내보내요. 0이면 꺼져요.', kind: 'int', def: '0', min: 0, max: 1440, since: '1.7.10' },
      { key: 'op-permission-level', label: '관리자 권한 단계', desc: '관리자가 쓸 수 있는 명령의 범위예요', kind: 'select', def: '4', options: PERM_LEVELS, since: '1.7.10' },
      { key: 'function-permission-level', label: '함수 권한 단계', desc: '데이터 팩의 함수가 실행될 때 쓰는 권한이에요', kind: 'select', def: '2', options: PERM_LEVELS, since: '1.12' },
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
        desc: '새 월드를 만들 때만 쓰여요',
        kind: 'select',
        def: 'minecraft:normal',
        options: [
          { value: 'minecraft:normal', label: '일반' },
          { value: 'minecraft:flat', label: '완전 평지' },
          { value: 'minecraft:large_biomes', label: '거대 생물 군계' },
          { value: 'minecraft:amplified', label: '대지형' },
          { value: 'minecraft:single_biome_surface', label: '단일 생물 군계' },
        ],
      },
      { key: 'generator-settings', label: '월드 생성 설정', desc: '완전 평지 같은 월드의 모양을 정하는 JSON 글이에요', kind: 'text', def: '', since: '1.1' },
      { key: 'generate-structures', label: '구조물 만들기', desc: '마을·요새 같은 구조물이에요', kind: 'bool', def: 'true' },
      { key: 'max-world-size', label: '월드 크기 한계', desc: '월드 경계의 최대 반경(블록 수)이에요', kind: 'int', def: '29999984', min: 1, max: 29999984, since: '1.7.10' },
      { key: 'initial-enabled-packs', label: '처음에 켤 데이터 팩', desc: '쉼표로 나눠 적어요. 새 월드를 만들 때만 쓰여요.', kind: 'text', def: 'vanilla', since: '1.19.3' },
      { key: 'initial-disabled-packs', label: '처음에 끌 데이터 팩', desc: '쉼표로 나눠 적어요. 새 월드를 만들 때만 쓰여요.', kind: 'text', def: '', since: '1.19.3' },
      {
        key: 'region-file-compression',
        label: '월드 파일 압축',
        kind: 'select',
        def: 'deflate',
        options: [
          { value: 'deflate', label: 'Deflate (기본, 가장 잘 맞아요)' },
          { value: 'lz4', label: 'LZ4 (빠르지만 조금 커요)' },
          { value: 'none', label: '압축 안 함' },
        ],
        since: '1.20.5',
      },
    ],
  },
  {
    id: 'network',
    title: '네트워크',
    rules: [
      { key: 'server-ip', label: '서버 주소 (IP)', desc: '비워 두면 모든 주소로 받아요', kind: 'text', def: '' },
      { key: 'motd', label: '서버 소개 글', desc: '멀티플레이 목록에 보이는 글이에요', kind: 'text', def: 'A Minecraft Server' },
      { key: 'max-players', label: '최대 인원', kind: 'int', def: '20', min: 1, max: 100000 },
      { key: 'online-mode', label: '정품 계정만 허용', desc: '끄면 누구나 다른 사람 이름으로 들어올 수 있어요. 정품 확인이 안 되는 서버(오프라인)에서만 끄세요.', kind: 'bool', def: 'true' },
      { key: 'prevent-proxy-connections', label: '프록시 접속 막기', kind: 'bool', def: 'false', since: '1.9' },
      { key: 'network-compression-threshold', label: '압축 기준 크기', desc: '이 바이트보다 큰 데이터만 압축해요. -1이면 압축하지 않아요.', kind: 'int', def: '256', min: -1, max: 1048576, since: '1.8' },
      { key: 'rate-limit', label: '초당 패킷 제한', desc: '한 사람이 초당 보낼 수 있는 패킷 수예요. 0이면 제한이 없어요.', kind: 'int', def: '0', min: 0, max: 1000000, since: '1.12' },
      { key: 'enable-status', label: '서버 상태 보이기', desc: '끄면 멀티플레이 목록에서 서버가 오프라인으로 보여요', kind: 'bool', def: 'true', since: '1.7' },
      { key: 'hide-online-players', label: '접속자 목록 숨기기', kind: 'bool', def: 'false', since: '1.18' },
      { key: 'enable-query', label: 'Query 켜기', desc: '서버 정보를 묻는 도구가 쓰는 기능이에요', kind: 'bool', def: 'false' },
      { key: 'query.port', label: 'Query 포트', kind: 'int', def: '25565', min: 1024, max: 65535 },
      { key: 'accepts-transfers', label: '서버 이동 받기', desc: '다른 서버에서 넘어오는 것을 받아요', kind: 'bool', def: 'false', since: '1.20.5' },
    ],
  },
  {
    id: 'performance',
    title: '성능',
    rules: [
      { key: 'view-distance', label: '시야 거리', desc: '클수록 멀리 보이지만 서버가 무거워져요', kind: 'int', def: '10', min: 2, max: 32 },
      { key: 'simulation-distance', label: '시뮬레이션 거리', desc: '작물·몬스터가 움직이는 범위예요', kind: 'int', def: '10', min: 2, max: 32, since: '1.18' },
      { key: 'entity-broadcast-range-percentage', label: '몹 보이는 거리 (%)', desc: '시야 거리에 대한 비율이에요', kind: 'int', def: '100', min: 10, max: 500, since: '1.9' },
      { key: 'max-tick-time', label: '멈춤 감지 시간 (ms)', desc: '한 틱이 이보다 오래 걸리면 서버를 끄는 안전장치예요. -1이면 꺼져요.', kind: 'int', def: '60000', min: -1, max: 2147483647, since: '1.7.10' },
      { key: 'max-chained-neighbor-updates', label: '연쇄 블록 갱신 한계', desc: '-1이면 제한이 없어요', kind: 'int', def: '1000000', min: -1, max: 2147483647, since: '1.19' },
      { key: 'sync-chunk-writes', label: '청크 바로 저장', desc: '켜면 안전하지만 조금 느려요', kind: 'bool', def: 'true', since: '1.14' },
      { key: 'use-native-transport', label: '빠른 네트워크 방식', desc: '리눅스에서 네트워크를 더 빠르게 처리해요', kind: 'bool', def: 'true', since: '1.12' },
      { key: 'pause-when-empty-seconds', label: '빈 서버 멈춤 시간 (초)', desc: '마지막 사람이 나간 뒤 이 초가 지나면 서버를 멈춰 둬요. 0이면 꺼져요.', kind: 'int', def: '60', min: -1, max: 2147483647, since: '1.21.2' },
    ],
  },
  {
    id: 'security',
    title: '보안',
    rules: [
      { key: 'white-list', label: '화이트리스트', desc: '켜면 플레이어 칸의 화이트리스트에 있는 사람만 들어와요', kind: 'bool', def: 'false' },
      { key: 'enforce-whitelist', label: '화이트리스트 바로 적용', desc: '목록을 바꾸면 이미 들어온 사람도 바로 내보내요', kind: 'bool', def: 'false', since: '1.7.10' },
      { key: 'enforce-secure-profile', label: '서명된 채팅만 허용', desc: '마인크래프트 계정의 서명 키가 없는 사람은 들어올 수 없어요', kind: 'bool', def: 'true', since: '1.19' },
      { key: 'log-ips', label: '접속자 IP 기록', kind: 'bool', def: 'true', since: '1.19.4' },
      { key: 'broadcast-console-to-ops', label: '콘솔 명령을 관리자에게 알리기', kind: 'bool', def: 'true', since: '1.9' },
      { key: 'broadcast-rcon-to-ops', label: 'RCON 명령을 관리자에게 알리기', kind: 'bool', def: 'true', since: '1.9' },
      { key: 'enable-jmx-monitoring', label: 'JMX 모니터링', desc: '서버 상태를 밖에서 들여다보는 기능이에요. 잘 모르면 끄세요.', kind: 'bool', def: 'false', since: '1.16' },
      { key: 'resource-pack', label: '리소스 팩 주소', desc: '접속하는 사람에게 받게 할 리소스 팩의 인터넷 주소예요', kind: 'text', def: '', since: '1.4.2' },
      { key: 'resource-pack-sha1', label: '리소스 팩 SHA-1', desc: '파일이 맞는지 확인하는 값이에요', kind: 'text', def: '', since: '1.4.2' },
      { key: 'resource-pack-prompt', label: '리소스 팩 안내 글', desc: '리소스 팩을 받을 때 보여 줄 글이에요', kind: 'text', def: '', since: '1.17' },
      { key: 'require-resource-pack', label: '리소스 팩 필수', desc: '켜면 리소스 팩을 거절한 사람은 들어올 수 없어요', kind: 'bool', def: 'false', since: '1.17' },
      { key: 'text-filtering-config', label: '채팅 거르기 설정', kind: 'text', def: '', since: '1.17' },
    ],
  },
];

export const KNOWN = new Set(GROUPS.flatMap((g) => g.rules.map((r) => r.key)));
// 화면에 보이지 않는 키: 포트(서버 설정에서), 비밀번호·열쇠가 들어 있는 것
export const HIDDEN = (key: string) => key === 'server-port' || /password|secret|token/i.test(key);

// 숫자 칸에 적는 동안: 숫자만 남긴다. 음수를 받는 규칙(min이 0보다 작음)은 맨 앞의 빼기도 남긴다.
export const typedInt = (rule: Rule, text: string) => ((rule.min ?? 0) < 0 && text.trimStart().startsWith('-') ? '-' : '') + text.replace(/\D/g, '');

// 값이 올바른지 (틀리면 이유). Rust가 한 번 더 검사한다.
export function checkValue(rule: Rule, value: string): string | null {
  if (rule.kind === 'int') {
    if (!/^-?\d+$/.test(value)) return '숫자를 적어 주세요.';
    const n = Number(value);
    if (rule.min != null && n < rule.min) return `${rule.min} 이상이어야 해요.`;
    if (rule.max != null && n > rule.max) return `${rule.max} 이하여야 해요.`;
  }
  if (rule.kind === 'text' && (value.includes('\n') || value.length > 500)) return '글이 너무 길어요.';
  return null;
}

// 이 마인크래프트 버전의 서버에 있는 설정인가 (버전을 모르면 보인다)
export const availableFor = (rule: Rule, mc: string): boolean => {
  if (!mc) return true;
  if (rule.since && compareVersions(mc, rule.since) < 0) return false;
  if (rule.until && compareVersions(mc, rule.until) >= 0) return false;
  return true;
};
