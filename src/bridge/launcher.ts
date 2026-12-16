// 기존 Electron 런처의 preload.js 자리: 화면 코드가 쓰는 window.launcher 창구를 Rust 명령(invoke)과 알림(event)으로 이어 준다.
// 이름과 인자 모양은 기존과 똑같이 둬서, 옛 런처의 화면 코드를 고치지 않고 옮겨 쓸 수 있도록 했다.
// 화면에서 받은 값은 여기서도 모양을 한 번 정리해서 보낸다 (Rust 쪽에서도 다시 검사한다).
import { invoke as tauriInvoke } from '../lib/tauri';
import { listen } from '@tauri-apps/api/event';
import { getTauriVersion } from '@tauri-apps/api/app';

// Rust 명령을 부른다. 돌려주는 값의 모양은 명령마다 달라서(Rust 쪽이 JSON을 만든다) 화면 코드 검사에서는 any로 둔다.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const invoke = (command: string, args?: Record<string, unknown>): Promise<any> => tauriInvoke<any>(command, args);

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
  startGame: (mode: unknown, world?: string | null) => invoke('game_start', { mode: str(mode), world: world ?? null }),
  cancelGame: () => invoke('game_cancel'),
  isGameInstalled: () => invoke('game_installed'),
  authStatus: () => invoke('auth_status'),
  login: () => invoke('auth_login'),
  getSkin: () => invoke('auth_skin'),
  getPlayerSkin: (uuid: unknown) => invoke('players_skin', { uuid: typeof uuid === 'string' ? uuid : '' }),
  logout: (clearBrowserLogin: unknown, id?: string) => invoke('auth_logout', { clearBrowser: clearBrowserLogin === true, id: id ?? null }),
  getModList: (forceRefresh: unknown) => invoke('mods_list', { forceRefresh: forceRefresh === true }),
  getModMeta: () => invoke('mods_meta'),
  openModLink: (fileName: unknown) => invoke('mods_open_link', { fileName: str(fileName) }),
  setModEnabled: (fileName: unknown, enabled: unknown) => invoke('mods_set_enabled', { fileName: str(fileName), enabled: enabled === true }),
  deleteMod: (fileName: unknown) => invoke('mods_delete', { fileName: str(fileName) }),
  moveDuplicateMod: (fileName: unknown) => invoke('mods_move_duplicate', { fileName: str(fileName) }),
  openModsFolder: () => invoke('mods_open_folder'),
  // kind: 'launcher'(런처) · 'server'(RPG 서버 모드) · 'pack'(id 인스턴스의 모드팩)
  getPatchNotes: (kind: 'launcher' | 'server' | 'pack', fresh?: unknown, id?: string) => invoke('patchnotes_get', { kind, fresh: fresh === true, id: id ?? null }),
  listScreenshots: () => invoke('screenshots_list'),
  getScreenshotThumb: (name: unknown) => invoke('screenshots_thumb', { name: str(name) }),
  openScreenshot: (name: unknown) => invoke('screenshots_open', { name: str(name) }),
  openScreenshotsFolder: () => invoke('screenshots_open_folder'),
  setOptionalMod: (id: unknown, enabled: unknown) => invoke('mods_set_optional', { id, enabled }),
  setOptionalPack: (packPath: unknown, enabled: unknown) => invoke('mods_set_optional_pack', { packPath, enabled }),
  setProtectedConfig: (configPath: unknown, protect: unknown) => invoke('mods_set_protected_config', { configPath, protect }),
  listShaders: () => invoke('shaders_list'),
  selectShader: (name: unknown) => invoke('shaders_select', { name: typeof name === 'string' ? name : null }),
  addShader: () => invoke('shaders_add'),
  trashShader: (name: unknown) => invoke('shaders_trash', { name: str(name) }),
  setShaderEngine: (enabled: unknown) => invoke('shaders_set_engine', { enabled: enabled === true }),
  openShadersFolder: () => invoke('shaders_open_folder'),
  getNotices: (cachedOnly: unknown) => invoke('notices_list', { cachedOnly: cachedOnly === true }),
  openNoticeLink: (id: unknown) => invoke('notices_open_link', { id }),
  onNoticesUpdated: (callback: () => void) => subscribe('notices:updated', () => callback()),
  checkConnections: () => invoke('net_check'),
  getServerStatus: () => invoke('server_status'),
  getSettings: () => invoke('settings_get'),
  // 인스턴스
  selectInstance: (id: unknown) => invoke('instance_select', { id: str(id) }),
  setInstanceMaxRam: (id: unknown, maxRam: unknown) => invoke('instance_set_max_ram', { id: str(id), maxRam: Number(maxRam) }),
  checkPackUpdate: (id: unknown) => invoke('packs_check_update', { id: str(id) }),
  getMemoryAdvice: () => invoke('settings_memory_advice'),
  setSettings: (changes: unknown) => invoke('settings_set', { changes }),
  pickJava: (slot: number) => invoke('settings_pick_java', { slot }),
  resetJava: (slot?: number) => invoke('settings_reset_java', { slot }), // 칸을 안 주면 예전에 고른 Java(모든 버전용)를 지운다
  getJavaInfo: () => invoke('settings_java_info'),
  openGameFolder: () => invoke('game_open_folder'),
  openDataFolder: () => invoke('settings_open_data_folder'),
  openBackupsFolder: () => invoke('backups_open_folder'),
  listBackups: () => invoke('backups_list'),
  restoreWorld: (backup: unknown, world: unknown) => invoke('backups_restore', { backup, world }),
  getLibraryInfo: () => invoke('library_info'),
  getLibraryUsage: () => invoke('library_usage'),
  cleanLibraryLogs: () => invoke('library_clean_logs'),
  getCacheInfo: () => invoke('cache_info'),
  clearCache: () => invoke('cache_clear_all'),
  pickLibraryFolder: () => invoke('library_pick'),
  pickDefaultLibraryFolder: () => invoke('library_pick_default'),
  moveLibrary: () => invoke('library_move'),
  cancelLibraryMove: () => invoke('library_cancel'),
  onLibraryProgress: (callback: (v: any) => void) => subscribe('library:progress', callback),
  // 테마: 창 제목 줄은 화면이 직접 그리므로(TitleBar.tsx) 테마 선택만 Rust에 알린다(대화 상자 색용).
  setTheme: (choice: unknown) => {
    invoke('theme_set', { choice: str(choice) }).catch(() => {});
  },
  // 화면 확대(%): 90·100·110·125. 창(WebView)을 키우고 창 최소 크기도 맞춘다 (Rust가 정해진 값만 받는다).
  setZoom: (percent: number) => {
    invoke('zoom_set', { percent }).catch(() => {});
  },
  getUpdateState: () => invoke('updater_get'),
  checkUpdate: () => invoke('updater_check'),
  installUpdate: () => invoke('updater_install'),
  onUpdateState: (callback: (v: any) => void) => subscribe('updater:state', callback),
  listLauncherVersions: () => invoke('updater_list_versions'),
  installLauncherVersion: (version: unknown) => invoke('updater_install_version', { version: str(version) }),
  onVersionProgress: (callback: (v: any) => void) => subscribe('updater:version-progress', callback),
  copyText: (text: unknown) => invoke('clipboard_copy', { text: typeof text === 'string' ? text : '' }),
  // 로그 줄: 하나씩(game:log) 또는 게임 로그처럼 묶어서(game:log-lines, Rust logbus::log_many) 온다. 받는 쪽은 늘 한 줄씩 받는다.
  onLog: (callback: (v: string) => void) => {
    const one = subscribe<string>('game:log', callback);
    const many = subscribe<string[]>('game:log-lines', (lines) => lines.forEach((l) => callback(l)));
    return () => {
      one();
      many();
    };
  },
  onGameCrashed: (callback: (v: any) => void) => subscribe('game:crashed', callback),
  openCrashReport: () => invoke('problem_open_crash'),
  copyCrashReport: () => invoke('problem_copy_crash'),
  makeProblemReport: () => invoke('problem_report'),
  showProblemReport: () => invoke('problem_show_report'),
  onState: (callback: (v: string) => void) => subscribe('game:state', callback),
};

declare global {
  interface Window {
    launcher: typeof launcher;
    __reactNav: { showPage: (name: string) => void };
  }
}
