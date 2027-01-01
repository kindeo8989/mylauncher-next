// window.launcher(src/bridge/launcher.ts)가 Rust 명령에서 받는 값의 모양.
// 각 모양은 Rust #[tauri::command]가 json!으로 만드는 값을 읽고 적었다. Rust 쪽이 바뀌면 여기도 같이 고친다.
// 다른 파일에 이미 같은 모양이 있으면(설정·모드 목록·서버 상태 등) 새로 만들지 않고 그것을 가져다 쓴다.
import type { ModListResult, ModMeta, ShaderData } from '../lib/mods/modTypes';
import type { Settings, SettingsData } from '../lib/settings/settingsStore';
import type { NetResult, ServerStatus } from '../lib/statusStores';
import type { MemoryAdvice } from '../lib/play/playDialogs';

export type { ModListResult, ModMeta, NetResult, ServerStatus, Settings, SettingsData, ShaderData, MemoryAdvice };

// ---- 계정 (Rust account/mod.rs, skin.rs) ----
export interface AuthStatus {
  name: string | null; // 로그인하지 않았으면 null
  id: string | null; // UUID
}
export interface LoginResult {
  ok: boolean;
  name: string | null;
  error?: string;
  cancelled?: boolean; // 사용자가 로그인 창을 직접 닫음 (안내 없이 조용히)
}
// 스킨: 성공하면 PNG data URL, 실패하면 이유 (스킨이 없는 계정은 noSkin)
export type SkinResult = { ok: true; dataUrl: string; slim: boolean; fromCache: boolean } | { ok: false; error: string; noSkin?: boolean };
// 링크 열기 답 (Rust packs::open_checked): needConfirm이면 host(사이트 이름)를 보이고 한 번 묻는다
export interface LinkOpenResult {
  ok: boolean;
  error?: string;
  needConfirm?: boolean;
  host?: string;
}
export interface LogoutResult {
  name: null;
  error?: string; // 저장 파일을 바꾸지 못해 로그아웃이 안 됐을 때 (아직 로그인 상태)
  warning?: string; // 로그아웃은 됐지만 옛 파일이나 마이크로소프트 계정 기록을 다 지우지 못했을 때
}

// ---- 소식 (Rust home/notices.rs, patchnotes.rs) ----
export interface Notice {
  id: number | string; // 사람이 쓴 공지는 숫자, 자동으로 만든 업데이트 소식은 "update-…" 글자
  label: string;
  title: string;
  date: string;
  body?: string; // 카드에 보이는 요약
  detail?: string; // 크게보기의 전체 내용
  imageUrl?: string | null; // 검사하고 줄인 JPEG data URL (사진이 아직 없으면 없음)
  link?: string | null; // 있으면 "자세히 보기"를 보인다 (주소는 Rust가 따로 들고 있다)
}
// 홈 맨 앞에 보이는 "지금 같이 하는 모드팩" (Rust home/notices.rs featured_pack): 코드가 있는 공지 중 가장 최근 것
export interface FeaturedPack {
  code: string; // 검사하고 다시 만든 공유 코드 (ML1-…)
  title: string; // 그 공지의 제목
  date: string;
  noticeId: number;
}
export interface NoticeResult {
  ok: boolean;
  error?: string;
  fromCache?: boolean;
  notices: Notice[];
  featuredPack?: FeaturedPack | null; // 없거나 공지를 못 받았으면 null
}
export interface PatchEntry {
  version: string;
  date?: string;
  title?: string;
  notes: string[];
  mc?: string[]; // 모드팩만: 이 버전의 마인크래프트 버전 (모르면 비어 있다)
}
export interface PatchNotesResult {
  ok: boolean;
  error?: string;
  entries: PatchEntry[];
  publishedAt?: number | null;
  fromCache?: boolean;
  note?: string; // 변경 내역이 없는 이유 (모드팩이 아닌 인스턴스 등)
}

// ---- 인스턴스·모드팩 ----
// 모드팩에 새 버전이 있는지 확인한 결과 (Rust packs/commands.rs packs_check_update)
export type PackUpdateCheck =
  | { ok: true; tracked: false; hasUpdate: false }
  | { ok: true; tracked: true; hasUpdate: false; current: string }
  | { ok: true; tracked: true; hasUpdate: true; latest: { id?: string; number?: string; name?: string }; current: string }
  | { ok: false; error: string };
export type OkResult = { ok: true } | { ok: false; error: string };

// ---- 스크린샷 (Rust game/instances/screenshots.rs) ----
export interface ScreenshotItem {
  name: string;
  size: number;
  mtimeMs: number;
}

// ---- 설정·Java (Rust game/config/settings_cmd.rs) ----
export type PickJavaResult = { ok: true; canceled?: undefined; settings: Settings } | { ok: false; canceled: true; error?: undefined; settings: Settings } | { ok: false; canceled?: false; error: string; settings: Settings };
// 지금 게임에 쓰일 Java를 Rust가 실제로 실행해 알아본 것
export interface JavaInfo {
  ok: boolean;
  pending?: boolean; // 아직 런처 전용 Java를 받기 전
  custom?: boolean;
  bundled?: boolean;
  major?: number;
  need?: number;
  slot?: number;
  is64?: boolean;
  error?: string;
}

// ---- 월드 백업 (Rust game/safety/backup.rs) ----
export interface Backup {
  name: string;
  kind: string; // update(모드팩 업데이트 전) / restore(복원 전에 옮겨 둔 월드)
  at: number;
  from: string | null;
  to: string | null;
  worlds: string[]; // 폴더 이름
  titles?: Record<string, string>; // 폴더 이름 → 게임 속 이름 (다른 것만)
}
export type RestoreResult = { ok: true; safety: string | null } | { ok: false; error: string };

// ---- 저장 공간 (Rust game/setup/move_library.rs, game/perf/usage.rs) ----
export interface LibraryInfo {
  root: string;
  missing: boolean;
  moving: boolean;
  defaultRoot: string;
  isDefault: boolean;
  inTemp: boolean;
  freeBytes: number;
  totalBytes: number;
}
// 폴더 고르기: 대화 상자를 그냥 닫으면 canceled, 검사에 걸리면 error
export type LibraryPick = { ok: true; canceled?: undefined; root: string; bytes: number } | { ok: false; canceled: true; error?: undefined } | { ok: false; canceled?: false; error: string };
export type LibraryMove = { ok: true; root: string; leftover: number } | { ok: false; error: string };
export interface LibraryProgress {
  done: number;
  total: number;
}
export interface UsageItem {
  key: string;
  label: string;
  bytes: number;
}
export interface Usage {
  total: number;
  items: UsageItem[];
  instances?: { name: string; bytes: number }[];
  shared: number;
  activeName?: string;
}
export type UsageResult = { ok: true; usage: Usage } | { ok: false; error: string };
export type CleanResult = { ok: true; freed: number; count: number } | { ok: false; error: string };
export type CacheInfo = { ok: true; cacheBytes: number; partBytes: number; partCount: number } | { ok: false; error: string };

// ---- 런처 업데이트 (Rust update/mod.rs) ----
export interface UpdateState {
  status: string; // idle / dev / checking / none / downloading / ready / error
  version?: string | null;
  percent?: number;
  error?: string;
}
export interface LauncherVersion {
  version: string;
  date: string;
  prerelease: boolean;
}
export type LauncherVersions = { ok: true; versions: LauncherVersion[] } | { ok: false; error: string };
export interface VersionProgress {
  version: string;
  phase: string; // download / verify
  percent: number;
}

// ---- 문제 보고·튕김 (Rust game/problem.rs, game/watch.rs) ----
export type ProblemReportResult = { ok: true; fileName: string | null } | { ok: false; error: string };
export interface CrashCause {
  id: string;
  title: string;
  advice: string;
}
// 같은 원인으로 튕긴 묶음 (Rust game/play/crash_groups.rs on_crash)
export interface CrashGroup {
  fp: string; // 튕김 지문 (튕기는 모드 찾기가 같은 이유인지 본다)
  title: string; // 원인 줄
  count: number; // 이번 것까지 같은 원인으로 튕긴 수
  fixes: string[]; // 지난번에 고친 방법 (최근 것 먼저)
  mods: { file: string; name: string }[]; // 이 인스턴스에 있는 관련 모드 (끄고 다시 시작)
}
export interface GameCrash {
  code: number | null;
  crashReport: string | null; // 오류 보고서 파일 이름
  reportSaved: boolean;
  causes: CrashCause[];
  server: boolean; // 튕긴 인스턴스가 RPG 서버 인스턴스
  id: string; // 튕긴 인스턴스
  group: CrashGroup | null;
}
