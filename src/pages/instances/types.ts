// 인스턴스 화면에서 같이 쓰는 자료 모양(Rust가 돌려주는 값)과 작은 상수·도우미.

// 플러그인 서버(내 서버 만들기 전용): 모드 대신 플러그인을 쓴다. 인스턴스에는 쓰지 않는다.
export type PluginLoader = 'paper' | 'purpur' | 'folia' | 'spigot' | 'craftbukkit';
export type Loader = 'vanilla' | 'forge' | 'neoforge' | 'fabric' | 'quilt' | PluginLoader;

export const LOADERS: { id: Loader; label: string }[] = [
  { id: 'vanilla', label: '바닐라' },
  { id: 'forge', label: 'Forge' },
  { id: 'neoforge', label: 'NeoForge' },
  { id: 'fabric', label: 'Fabric' },
  { id: 'quilt', label: 'Quilt' },
];

export const PLUGIN_LOADERS: { id: PluginLoader; label: string }[] = [
  { id: 'paper', label: 'Paper' },
  { id: 'purpur', label: 'Purpur' },
  { id: 'folia', label: 'Folia' },
  { id: 'spigot', label: 'Spigot' },
  { id: 'craftbukkit', label: 'CraftBukkit' },
];

// 로더 버전이 빌드 번호(숫자)인 플러그인 서버. Spigot·CraftBukkit은 직접 만들어서 마인크래프트 버전이 곧 버전이다.
export const hasBuildNumbers = (id: string) => ['paper', 'purpur', 'folia'].includes(id);

export const isPluginLoader = (id: string): id is PluginLoader => PLUGIN_LOADERS.some((l) => l.id === id);

export const loaderLabel = (id: string) => LOADERS.find((l) => l.id === id)?.label ?? PLUGIN_LOADERS.find((l) => l.id === id)?.label ?? id;

interface PackSource {
  provider: string;
  projectId: string;
  versionId: string;
  versionName: string;
  title: string;
}

// 인스턴스별 분위기: 포인트 색 이름(custom이면 색도)과 밝기. 빈 칸은 전체 설정을 따른다
export type LookPalette = 'torch' | 'forest' | 'gold' | 'overworld' | 'nether' | 'end' | 'custom' | 'fromBg' | 'fromSkin';
export interface InstanceLook {
  palette?: LookPalette;
  custom?: string; // #rrggbb (palette가 custom일 때)
  theme?: 'light' | 'dark';
}

export interface Instance {
  id: string;
  name: string;
  mcVersion: string;
  loader: Loader;
  loaderVersion: string;
  managed: string | null;
  source: PackSource | null;
  icon: string | null;
  created: string;
  lastPlayed: string | null;
  playSeconds: number;
  installed: boolean;
  locked: boolean;
  manualCount: number;
  // 모드팩이 따로 받으라고 적어 둔 파일 중 아직 없는 수 (packs/checker.rs)
  checkerCount: number;
  // 다른 런처에서 가져온 인스턴스의 원본 폴더 (아니면 없음)
  origin?: string;
  // 이 인스턴스만의 홈 배경 id (없으면 전체 설정을 따른다)
  background?: string;
  // 이 인스턴스만의 화면 분위기 (없으면 전체 설정을 따른다). Rust instance.rs의 Look과 같다
  look?: InstanceLook;
  // 가져온 모드팩인데 모드팩이 넣은 파일 목록을 모른다 (모드팩 업데이트 때 예전 파일을 못 지울 수 있다)
  packUntracked?: boolean;
}

// spark 프로파일 요약 (Rust mods/spark.rs inst_spark_summary)
export interface SparkSummary {
  ok: boolean;
  error?: string;
  supported?: boolean; // Forge·NeoForge·Fabric·Quilt만 true
  installed?: boolean; // 켜진 spark 모드가 있음
  has?: boolean; // 읽은 프로파일이 있음
  file?: string;
  when?: number; // 파일 시각 (ms)
  reason?: string; // 파일은 있는데 읽지 못한 이유
  threads?: string[];
  idlePct?: number; // 쉬는 시간(sleep·park) 비율. top의 %는 이것을 뺀 나머지 기준
  top?: { modId: string; name: string | null; file: string | null; pct: number; other: boolean }[];
}

// 모드별 로딩 시간 (Rust game/perf/loadtime.rs inst_load_times, Forge만)
export interface LoadTimes {
  ok: boolean;
  error?: string;
  supported?: boolean; // Forge 인스턴스만 true
  has?: boolean;
  reason?: string; // has가 false인 이유 (아직 기록 없음 등)
  count?: number;
  sumMs?: number;
  top?: { modId: string; ms: number }[]; // 큰 것부터 10개
  when?: number | null; // debug.log 바뀐 시각 (ms)
}

// 로딩 시간 기록·비교 (Rust game/perf/startup_time.rs inst_startup_time)
export interface StartupEntry {
  at: string;
  secs: number;
  exact: boolean; // ModernFix가 잰 값이면 true, 아니면 로그로 대략
  mods: number;
  maxRam: number;
  jvmArgs: string;
}
export interface StartupTime {
  ok: boolean;
  error?: string;
  last?: StartupEntry | null;
  prev?: StartupEntry | null;
  change?: { delta: number; what: string[]; undoRam: number | null } | null; // 설정이 바뀐 뒤 크게 달라졌을 때만
  perf?: { mods: number; query: string } | null; // 성능 모드(ModernFix·FerriteCore)가 없을 때만
}

// 월드를 다른 인스턴스로 복사 (Rust game/safety/world_check.rs world_check·inst_world_copy)
export interface WorldCheck {
  ok: boolean;
  error?: string;
  mcFrom?: string | null; // 월드를 만든 버전 (level.dat Data.Version.Name)
  mcTo?: string;
  newer?: boolean; // 받는 인스턴스보다 새 버전 월드
  older?: boolean;
  loader?: 'forge' | 'fabric' | 'vanilla' | 'unknown';
  missing?: string[]; // 블록·아이템을 넣은 모드 중 받는 쪽에 없는 것 (modId)
  missingOther?: string[]; // 그 밖에 빠진 모드
}
export interface WorldCopyResult {
  ok: boolean;
  error?: string;
  world?: string; // 받는 쪽에 생긴 폴더 이름 (같은 이름이 있으면 뒤에 번호)
  to?: string;
}

// 버전 올리기 도우미 (Rust mods/tools/upgrade.rs inst_upgrade_check·inst_upgrade_run)
export type UpgradeStatus = 'ok' | 'missing' | 'unknown' | 'blocked';
export interface UpgradeRow {
  file: string; // 지금 mods 폴더의 파일 이름
  disabled: boolean;
  status: UpgradeStatus; // ok: 새 버전 있음, missing: 모드는 알지만 새 버전 없음, unknown: 어느 사이트도 모름, blocked: CurseForge 받기 막힘
  source: '' | 'modrinth' | 'curseforge';
  newFile: string | null; // 새로 받을 파일 이름
  note: string; // 새 버전 번호 또는 못 받는 까닭
}
export interface UpgradeSummary {
  ok: number;
  missing: number;
  unknown: number;
  blocked: number;
}
export interface UpgradeCheck {
  ok: boolean;
  error?: string;
  rows?: UpgradeRow[];
  summary?: UpgradeSummary;
  curseforgeChecked?: boolean; // CurseForge 열쇠가 없으면 Modrinth만 봤다
}
export interface UpgradeRunResult {
  ok: boolean;
  error?: string;
  id?: string; // 새로 만든 인스턴스
  name?: string;
  summary?: UpgradeSummary;
}

// 두 인스턴스 비교 (Rust mods/tools/compare.rs inst_compare, mods/tools/diff.rs ModEntry)
export interface CompareMod {
  file: string;
  modId: string | null;
  name: string;
  version: string | null;
  enabled: boolean;
}
export interface CompareSide {
  id: string;
  name: string;
  mcVersion: string;
  loader: Loader;
  loaderVersion: string;
  maxRam: number;
  javaPath: string | null;
  pack: string | null;
  server: boolean;
}
interface NameDiff {
  onlyA: string[];
  onlyB: string[];
  same: number;
}
export interface CompareResult {
  ok: boolean;
  error?: string;
  a?: CompareSide;
  b?: CompareSide;
  mods?: { onlyA: CompareMod[]; onlyB: CompareMod[]; different: { key: string; name: string; before: CompareMod; after: CompareMod }[]; same: number };
  resourcepacks?: NameDiff;
  shaderpacks?: NameDiff;
}

export interface ListResult {
  ok: boolean;
  error?: string;
  active?: string;
  instances?: Instance[];
  created?: string;
}

export interface McVersion {
  id: string;
  type: string;
}

export interface LoaderVersion {
  version: string;
  recommended: boolean;
}

export interface Hit {
  id: string;
  title: string;
  description: string;
  icon: string | null;
  downloads: number;
  author: string | null;
  kind?: string; // 제작자 페이지: 종류 (modpacks·mods·plugins·shaderpacks·resourcepacks·datapacks·worlds)
  authorId?: string | null; // CurseForge 제작자 숫자 id (제작자 페이지로 가는 데 쓴다. Modrinth는 이름으로 찾아서 없다)
  org?: { id: string; name: string } | null; // Modrinth 단체가 올린 것이면 그 단체 (만든 사람 자리에 이 이름을 보이고, 누르면 단체의 작품 목록)
  follows?: number; // 팔로워 수 (찾아서 받기 창)
  updated?: string; // 마지막으로 바뀐 때 (인스턴스의 받기 화면)
  mc?: string[]; // 모드팩 찾기: 지원하는 마인크래프트 버전 (Modrinth·CurseForge)
  tags?: string[]; // 분류 (Modrinth는 영문 id, CurseForge는 영문 이름)
  loaders?: string[]; // 모드 로더 (Modrinth는 분류 이름이 섞여 있어 화면에서 거른다)
  mark?: 'sponsored' | 'gem' | 'popular' | null; // 모드팩 찾기: CurseForge가 붙인 표시
}

export interface PackVersion {
  id: string;
  name: string;
  number: string;
  mc: string[];
  loaders: string[];
  date: string;
  type: string; // release / beta / alpha
  downloads?: number | null;
}

export interface Manual {
  name: string;
  folder: string;
  url: string | null;
  sourceUrl?: string | null; // 만든 사람의 GitHub 저장소 (있을 때만)
}

// 지문을 모르는 직접 받을 파일의 후보 (다운로드 폴더에서 이름이 같은 파일). 사용자가 [넣기]를 눌러야 넣는다. Rust packs/manual.rs와 같은 모양
export interface ManualCandidate {
  name: string;
  folder: string;
  size: number;
  modified: number; // 고친 시각(ms)
  sha1: string;
}
// 악성코드 흔적이 있어 넣지 않은 파일
export interface ManualBlocked {
  name: string;
  reason: string;
}
export interface ManualResult {
  ok: boolean;
  error?: string;
  imported?: string[];
  skipped?: string[]; // 사용자가 넣어 둔 같은 모드가 더 새 버전이라 넣지 않은 것
  remaining?: Manual[];
  candidates?: ManualCandidate[];
  blocked?: ManualBlocked[];
  busy?: boolean; // 게임이 켜져 있거나 받는 중이라 넣지 않았다
}
export interface ManualAccept {
  ok: boolean;
  error?: string;
  accepted?: boolean; // 거짓이면 악성코드 흔적 때문에 넣지 않은 것 (reason)
  reason?: string;
}

export interface PackState {
  state: 'running' | 'done' | 'error';
  error?: string;
  result?: { instanceId: string; name: string; manual: Manual[]; gameNote?: string | null; note?: string | null };
  // 받는 중: 어느 인스턴스인지(아직 만들기 전이면 null), 이름, 지금 하는 일, 퍼센트(모르면 null), 속도·남은 시간
  instanceId?: string | null;
  name?: string;
  text?: string;
  percent?: number | null;
  detail?: string;
  update?: boolean; // 이미 있는 인스턴스를 바꾸는 모드팩 업데이트 (다른 런처에서 가져오기는 보내지 않는다)
  // 실패: 같은 것을 다시 시도할 수 있는지와 파일이 어떻게 됐는지 (Rust packs/retry.rs. 취소면 없다)
  retry?: boolean;
  after?: 'none' | 'removed' | 'restored' | 'partial';
}

export interface Installing {
  id: string | null;
  name: string;
  text: string;
  percent: number | null;
  detail: string;
  update?: boolean; // 런처 화면이 붙이는 값: 새로 설치가 아니라 모드팩 업데이트
}

export interface UpdateInfo {
  ok: boolean;
  tracked?: boolean;
  hasUpdate?: boolean;
  latest?: { id: string; name: string | null; number: string | null };
  error?: string;
  // 서버 인스턴스: 서버 모드 목록과 비교해 새로 받을 모드 수와 크기
  serverCount?: number;
  serverBytes?: number;
}

// 큰 수를 한국어 단위로: 1.9만 · 2,580만 · 1.2억 (받은 수·찾은 수)
const trim1 = (x: number) => x.toFixed(1).replace(/\.0$/, '');
export const count = (n: number) => (n >= 100_000_000 ? `${trim1(n / 100_000_000)}억` : n >= 100_000 ? `${Math.round(n / 10_000).toLocaleString('ko-KR')}만` : n >= 10_000 ? `${trim1(n / 10_000)}만` : n.toLocaleString('ko-KR'));

export const PROVIDER_LABEL: Record<string, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge', ftb: 'FTB' };

// 모드 찾기 창에서 고를 수 있는 모드 버전 한 줄 (Rust mods/finder/modrinth_find.rs의 version_row)
export interface ModVersion {
  id: string;
  name: string;
  number: string;
  type: string; // release | beta | alpha
  date: string;
  mc: string[];
  loaders?: string[];
  downloads?: number | null;
  sha1?: string | null; // 주 파일의 지문 (두 사이트의 같은 버전을 짝지을 때. 모드팩 버전에는 없다)
}

// 관리 화면 "세계" 탭 (Rust game/instances/instance_files.rs가 보낸다)
export interface InstWorld {
  name: string; // 폴더 이름 (명령에 보낸다)
  title: string; // 게임 속 이름 (보여 주기만 한다. 못 읽으면 폴더 이름)
  size: number;
  playedMs: number;
  icon: string | null;
}

export interface InstWorldsResult {
  ok: boolean;
  error?: string;
  worlds?: InstWorld[];
  backup?: string;
}

// 관리 화면 "스크린샷" 탭
export interface InstShot {
  name: string;
  size: number;
  mtimeMs: number;
}

export interface InstShotsResult {
  ok: boolean;
  error?: string;
  shots?: InstShot[];
}

// 업데이트 확인 결과: 파일 하나의 새 버전 (Rust mods/finder/modrinth_find.rs의 inst_mods_check_updates)
export interface ModUpdate {
  file: string;
  versionId: string;
  number: string;
  type: string; // release | beta | alpha
  size: number | null;
  pinned: boolean; // 버전을 고정한 모드 (새 버전이 있다는 것만 알린다)
}

// 관리 화면 "모드" 탭의 모드 한 줄 (Rust mods/local/instance_mods.rs가 보낸다). 이름·버전 등은 jar 안에서 읽은 값이라 없을 수 있다.
export interface InstMod {
  file: string;
  size: number;
  enabled: boolean;
  pinned?: boolean; // 버전 고정 (Rust mods/local/pins.rs)
  name?: string | null;
  modId?: string | null; // 모드 파일에 적힌 id
  version?: string | null;
  description?: string | null;
  authors?: string | null;
  icon?: string | null;
}

// 인터넷에서 찾은 모드 정보 (Rust mods/finder/online.rs가 보낸다): 파일 이름 → 이름·그림·페이지
export interface ModOnline {
  ids?: { modrinth?: string; curseforge?: string }; // 사이트의 프로젝트 번호 (아는 것만)
  name: string | null;
  text: string | null;
  icon: string | null;
  author: string | null;
  url: string | null;
  // 위키·이슈·소스 주소 (있는 것만). 열기는 Rust open_mod_link가 기억해 둔 주소로 한다
  links?: Partial<Record<ModLinkKind, string>>;
}

export type ModLinkKind = 'wiki' | 'issues' | 'source'; // Rust mods/finder/online.rs LINK_KINDS와 같다
export const MOD_LINK_LABEL: Record<ModLinkKind, string> = { wiki: '위키', issues: '문제 알리기', source: '소스' };

export interface OpenLinkResult {
  ok: boolean;
  error?: string;
  needConfirm?: boolean;
  host?: string;
}

// 찾아서 받기 창의 종류와, 받은 뒤 돌아오는 결과 (모드면 mods, 팩이면 packs가 들어 있다)
export type FindKind = 'mods' | PackFolder;
export type FindResult = InstModsResult & InstPacksResult & { openUrl?: string; depsOnly?: boolean }; // openUrl: 만든 사람이 받기를 막은 파일의 CurseForge 페이지, depsOnly: 고른 것은 이미 있어 빠진 필수 모드만 받음

// 관리 화면 "리소스 팩"·"셰이더 팩" 탭 (Rust mods/local/instance_packs.rs가 보낸다). folder는 zip이 아니라 폴더로 둔 팩.
export type PackFolder = 'resourcepacks' | 'shaderpacks';

export interface InstPack {
  name: string;
  size: number;
  folder: boolean;
  icon?: string | null; // 팩 안의 pack.png (작은 PNG data URL)
  server?: boolean; // 서버 목록이 받은 팩 (서버 인스턴스만. 여기서 지울 수 없다)
}

export interface InstPacksResult {
  ok: boolean;
  error?: string;
  canceled?: boolean;
  managed?: boolean;
  packs?: InstPack[];
  added?: string[];
  skipped?: string[];
}

export interface InstModsResult {
  pending?: boolean; // 아직 안 읽은 모드 파일이 있다 (quick으로 불렀을 때)
  ok: boolean;
  error?: string;
  canceled?: boolean;
  managed?: boolean; // 서버 모드로 관리하는 인스턴스 (여기서는 바꾸지 않는다)
  mods?: InstMod[];
  added?: string[];
  skipped?: string[];
  warnings?: string[]; // 월드 받기: 넣었지만 알려 둘 것 (다른 버전용·모드로 만든 월드)
}

// 다른 런처에서 가져오기 (Rust packs/import_local/mod.rs의 import_scan·import_pick_folder)
export type ImportSource = 'curseforge' | 'modrinth' | 'prism';

export interface ImportCandidate {
  key: string; // 경로 대신 이것으로 가리킨다
  source: ImportSource;
  name: string;
  mc: string;
  loader: Loader;
  loaderVersion: string;
  modCount: number;
  bytes: number; // 월드를 뺀 크기 (어림값일 수 있다)
  saveBytes: number; // 월드 크기
  approx: boolean;
  pack: string | null; // 모드팩 이름 (모드팩에서 만든 것만)
  already: boolean; // 이미 가져온 적 있다
  ok: boolean;
  why: string; // 못 가져오는 이유
}

export interface ImportScan {
  ok: boolean;
  canceled?: boolean;
  error?: string;
  items?: ImportCandidate[];
  failed?: { source: string; reason: string }[];
}

export const IMPORT_SOURCE_LABEL: Record<ImportSource, string> = { curseforge: 'CurseForge', modrinth: 'Modrinth 앱', prism: '프리즘' };

// 바뀐 점 정리 (M, Rust mods/tools/patchnotes.rs summary): tm_notes · inst_export_notes
export interface PatchNotes {
  ok: boolean;
  error?: string;
  added?: number;
  updated?: number;
  removed?: number;
  same?: number;
  markdown?: string; // ## 추가 / ## 업데이트 / ## 삭제 초안
  first?: boolean; // inst_export_notes: 처음 내보내기
  since?: string; // inst_export_notes: 지난번 내보낸 버전
}

// 모드팩 섞기 (V, Rust mods/tools/merge.rs): 두 인스턴스의 모드 한 줄
export interface MergeRow {
  key: string; // id:<modId> 또는 file:<파일 이름>
  name: string;
  a: CompareMod | null;
  b: CompareMod | null;
  kind: 'same' | 'differ' | 'onlyA' | 'onlyB';
  pick: 'a' | 'b'; // 기본 고르기 (버전이 다르면 새 쪽)
}
export type MergePick = 'a' | 'b' | 'none';
export interface MergePreview {
  ok: boolean;
  error?: string;
  a?: { id: string; name: string; loaderVersion: string };
  b?: { id: string; name: string; loaderVersion: string };
  rows?: MergeRow[];
  count?: number; // 고른 모드 수
  clash?: string[]; // 파일 이름이 겹쳐서 빠지는 B 쪽 파일
  problems?: { kind: 'duplicate' | 'missing' | 'loader' | 'version'; title: string; files: string[] }[];
}
export interface MergeCreated {
  ok: boolean;
  error?: string;
  id?: string;
  name?: string;
  mods?: number;
  clash?: string[];
}
