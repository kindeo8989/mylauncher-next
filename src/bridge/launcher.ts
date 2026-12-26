// 기존 Electron 런처의 preload.js 자리: 화면 코드가 쓰는 window.launcher 창구를 Rust 명령(invoke)과 알림(event)으로 이어 준다.
// 이름과 인자 모양은 기존과 똑같이 둬서, 옛 런처의 화면 코드를 고치지 않고 옮겨 쓸 수 있도록 했다.
// 화면에서 받은 값은 여기서도 모양을 한 번 정리해서 보낸다 (Rust 쪽에서도 다시 검사한다).
import { invoke as tauriInvoke } from '../lib/tauri';
import { listen } from '@tauri-apps/api/event';
import { getTauriVersion } from '@tauri-apps/api/app';
import type { ListResult } from '../pages/instances/types';
import type {
  AuthStatus,
  Backup,
  CacheInfo,
  CleanResult,
  GameCrash,
  JavaInfo,
  LauncherVersions,
  LibraryInfo,
  LibraryMove,
  LibraryPick,
  LibraryProgress,
  LoginResult,
  LinkOpenResult,
  LogoutResult,
  MemoryAdvice,
  ModListResult,
  ModMeta,
  NetResult,
  NoticeResult,
  OkResult,
  PackUpdateCheck,
  PatchNotesResult,
  PickJavaResult,
  ProblemReportResult,
  RestoreResult,
  ScreenshotItem,
  ServerStatus,
  Settings,
  SettingsData,
  ShaderData,
  SkinResult,
  UpdateState,
  UsageResult,
  VersionProgress,
} from './types';

// Rust 명령을 부른다. 돌려주는 값의 모양은 명령마다 아래에서 적는다 (모양은 ./types.ts, 근거는 각 Rust 명령의 json!).
const invoke = <T>(command: string, args?: Record<string, unknown>): Promise<T> => tauriInvoke<T>(command, args);

// Rust가 보내는 알림을 받는 창구. 돌려주는 함수를 부르면 받기를 그만둔다.
function subscribe<T>(channel: string, callback: (value: T) => void): () => void {
  let stop: (() => void) | null = null;
  let stopped = false;
  listen<T>(channel, (event) => callback(event.payload)).then((unlisten) => {
    if (stopped) unlisten();
    else stop = unlisten;
  });
  return () => {
    stopped = true;
    stop?.();
  };
}

const str = (v: unknown) => String(v);

const versions = { tauri: '2', webview: '' };
getTauriVersion()
  .then((v) => (versions.tauri = v))
  .catch(() => {});
versions.webview = (/Edg\/([\d.]+)/.exec(navigator.userAgent) || /Chrome\/([\d.]+)/.exec(navigator.userAgent) || ['', '?'])[1];

export const launcher = {
  versions,
  // instanceId: 플레이를 누른 순간의 인스턴스. Rust는 지금 고른 것과 다르면 시작하지 않는다.
  startGame: (mode: unknown, world?: string | null, instanceId?: string | null) => invoke<void>('game_start', { mode: str(mode), world: world ?? null, instanceId: instanceId ?? null }),
  cancelGame: () => invoke<boolean>('game_cancel'),
  isGameInstalled: () => invoke<boolean>('game_installed'),
  authStatus: () => invoke<AuthStatus>('auth_status'),
  login: () => invoke<LoginResult>('auth_login'),
  getSkin: () => invoke<SkinResult>('auth_skin'),
  getPlayerSkin: (uuid: unknown) => invoke<SkinResult>('players_skin', { uuid: typeof uuid === 'string' ? uuid : '' }),
  logout: (clearBrowserLogin: unknown, id?: string) => invoke<LogoutResult>('auth_logout', { clearBrowser: clearBrowserLogin === true, id: id ?? null }),
  getModList: (forceRefresh: unknown) => invoke<ModListResult>('mods_list', { forceRefresh: forceRefresh === true }),
  getModMeta: () => invoke<Record<string, ModMeta>>('mods_meta'),
  // 목록에 없는 사이트는 confirmed가 true일 때만 연다 (needConfirm이 오면 화면이 사이트 이름을 보이고 한 번 묻는다)
  openModLink: (fileName: unknown, confirmed?: boolean) => invoke<LinkOpenResult>('mods_open_link', { fileName: str(fileName), confirmed: confirmed === true }),
  setModEnabled: (fileName: unknown, enabled: unknown) => invoke<ModListResult>('mods_set_enabled', { fileName: str(fileName), enabled: enabled === true }),
  deleteMod: (fileName: unknown) => invoke<ModListResult>('mods_delete', { fileName: str(fileName) }),
  moveDuplicateMod: (fileName: unknown) => invoke<ModListResult>('mods_move_duplicate', { fileName: str(fileName) }),
  openModsFolder: () => invoke<string>('mods_open_folder'),
  // kind: 'launcher'(런처) · 'server'(RPG 서버 모드) · 'pack'(id 인스턴스의 모드팩)
  getPatchNotes: (kind: 'launcher' | 'server' | 'pack', fresh?: unknown, id?: string) => invoke<PatchNotesResult>('patchnotes_get', { kind, fresh: fresh === true, id: id ?? null }),
  listScreenshots: () => invoke<ScreenshotItem[]>('screenshots_list'),
  getScreenshotThumb: (name: unknown) => invoke<string | null>('screenshots_thumb', { name: str(name) }),
  openScreenshot: (name: unknown) => invoke<string>('screenshots_open', { name: str(name) }),
  openScreenshotsFolder: () => invoke<string>('screenshots_open_folder'),
  setOptionalMod: (id: unknown, enabled: unknown) => invoke<ModListResult>('mods_set_optional', { id, enabled }),
  setOptionalPack: (packPath: unknown, enabled: unknown) => invoke<ModListResult>('mods_set_optional_pack', { packPath, enabled }),
  setProtectedConfig: (configPath: unknown, protect: unknown) => invoke<ModListResult>('mods_set_protected_config', { configPath, protect }),
  listShaders: () => invoke<ShaderData>('shaders_list'),
  selectShader: (name: unknown) => invoke<ShaderData>('shaders_select', { name: typeof name === 'string' ? name : null }),
  addShader: () => invoke<ShaderData>('shaders_add'),
  trashShader: (name: unknown) => invoke<ShaderData>('shaders_trash', { name: str(name) }),
  setShaderEngine: (enabled: unknown) => invoke<ShaderData>('shaders_set_engine', { enabled: enabled === true }),
  openShadersFolder: () => invoke<string>('shaders_open_folder'),
  getNotices: (cachedOnly: unknown) => invoke<NoticeResult>('notices_list', { cachedOnly: cachedOnly === true }),
  openNoticeLink: (id: unknown, confirmed?: boolean) => invoke<LinkOpenResult>('notices_open_link', { id, confirmed: confirmed === true }),
  onNoticesUpdated: (callback: () => void) => subscribe('notices:updated', () => callback()),
  checkConnections: () => invoke<NetResult>('net_check'),
  getServerStatus: () => invoke<ServerStatus>('server_status'),
  getSettings: () => invoke<SettingsData>('settings_get'),
  // 인스턴스
  selectInstance: (id: unknown) => invoke<ListResult>('instance_select', { id: str(id) }),
  setInstanceMaxRam: (id: unknown, maxRam: unknown) => invoke<OkResult>('instance_set_max_ram', { id: str(id), maxRam: Number(maxRam) }),
  checkPackUpdate: (id: unknown) => invoke<PackUpdateCheck>('packs_check_update', { id: str(id) }),
  getMemoryAdvice: () => invoke<MemoryAdvice | null>('settings_memory_advice'),
  setSettings: (changes: unknown) => invoke<Settings>('settings_set', { changes }),
  pickJava: (slot: number) => invoke<PickJavaResult>('settings_pick_java', { slot }),
  resetJava: (slot?: number) => invoke<Settings>('settings_reset_java', { slot }), // 칸을 안 주면 예전에 고른 Java(모든 버전용)를 지운다
  getJavaInfo: () => invoke<JavaInfo>('settings_java_info'),
  openGameFolder: () => invoke<string>('game_open_folder'),
  openDataFolder: () => invoke<string>('settings_open_data_folder'),
  openBackupsFolder: () => invoke<string>('backups_open_folder'),
  // id를 안 주면 고른 인스턴스
  listBackups: (id?: string) => invoke<Backup[]>('backups_list', id ? { id } : {}),
  restoreWorld: (backup: unknown, world: unknown, id?: string) => invoke<RestoreResult>('backups_restore', { backup, world, ...(id ? { id } : {}) }),
  getLibraryInfo: () => invoke<LibraryInfo>('library_info'),
  getLibraryUsage: () => invoke<UsageResult>('library_usage'),
  cleanLibraryLogs: () => invoke<CleanResult>('library_clean_logs'),
  getCacheInfo: () => invoke<CacheInfo>('cache_info'),
  clearCache: () => invoke<CleanResult>('cache_clear_all'),
  pickLibraryFolder: () => invoke<LibraryPick>('library_pick'),
  pickDefaultLibraryFolder: () => invoke<LibraryPick>('library_pick_default'),
  moveLibrary: () => invoke<LibraryMove>('library_move'),
  cancelLibraryMove: () => invoke<boolean>('library_cancel'),
  onLibraryProgress: (callback: (v: LibraryProgress) => void) => subscribe<LibraryProgress>('library:progress', callback),
  // 테마: 창 제목 줄은 화면이 직접 그리므로(TitleBar.tsx) 테마 선택만 Rust에 알린다(대화 상자 색용).
  setTheme: (choice: unknown) => {
    invoke<void>('theme_set', { choice: str(choice) }).catch(() => {});
  },
  // 화면 확대(%): 90·100·110·125. 창(WebView)을 키우고 창 최소 크기도 맞춘다 (Rust가 정해진 값만 받는다).
  setZoom: (percent: number) => {
    invoke<void>('zoom_set', { percent }).catch(() => {});
  },
  getUpdateState: () => invoke<UpdateState>('updater_get'),
  checkUpdate: () => invoke<UpdateState>('updater_check'),
  installUpdate: () => invoke<OkResult>('updater_install'),
  onUpdateState: (callback: (v: UpdateState) => void) => subscribe<UpdateState>('updater:state', callback),
  listLauncherVersions: () => invoke<LauncherVersions>('updater_list_versions'),
  installLauncherVersion: (version: unknown) => invoke<OkResult>('updater_install_version', { version: str(version) }),
  onVersionProgress: (callback: (v: VersionProgress) => void) => subscribe<VersionProgress>('updater:version-progress', callback),
  copyText: (text: unknown) => invoke<boolean>('clipboard_copy', { text: typeof text === 'string' ? text : '' }),
  // 로그 복사: 로그인 토큰 같은 비밀과 사용자 이름이 든 경로를 가리고 복사한다 (문제 보고서와 같은 규칙). 주소·코드·링크는 copyText로.
  copyLog: (text: unknown) => invoke<boolean>('clipboard_copy_log', { text: typeof text === 'string' ? text : '' }),
  // 로그 줄: 하나씩(game:log) 또는 게임 로그처럼 묶어서(game:log-lines, Rust logbus::log_many) 온다. 받는 쪽은 늘 한 줄씩 받는다.
  onLog: (callback: (v: string) => void) => {
    const one = subscribe<string>('game:log', callback);
    const many = subscribe<string[]>('game:log-lines', (lines) => lines.forEach((l) => callback(l)));
    return () => {
      one();
      many();
    };
  },
  onGameCrashed: (callback: (v: GameCrash) => void) => subscribe<GameCrash>('game:crashed', callback),
  openCrashReport: () => invoke<string>('problem_open_crash'),
  copyCrashReport: () => invoke<boolean>('problem_copy_crash'),
  makeProblemReport: () => invoke<ProblemReportResult>('problem_report'),
  showProblemReport: () => invoke<string>('problem_show_report'),
  onState: (callback: (v: string) => void) => subscribe('game:state', callback),
};

declare global {
  interface Window {
    launcher: typeof launcher;
    __reactNav: { showPage: (name: string) => void };
  }
}
