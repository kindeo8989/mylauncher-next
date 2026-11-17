// 게임 시작 코드(lib/playFlow.ts)가 알게 된 런처 정보를 React 화면에 알려 주는 곳.
// 패치노트 화면의 "내 버전" 표시처럼, 값은 옛 코드가 만들고 React가 읽는다.

// 설정 화면을 열 때 받아 둔 정보 중 React가 쓰는 부분 (모양은 Rust 쪽 game/settings_cmd.rs가 정한다)
export interface SettingsMeta {
  info?: {
    managed?: boolean; // false면 서버 인스턴스가 아니다
    pack?: { version?: string } | null; // 모드팩으로 설치한 버전
    launcherVersion?: string;
  };
}

let meta: SettingsMeta | null = null;
let installedModpack: string | null = null; // 마지막으로 끝까지 받은 서버 모드팩 버전 (모드 목록이 알려 준다. 모르면 null)
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((fn) => fn());

export function subscribeLauncherInfo(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}

export const getSettingsMetaForReact = () => meta;
export function publishSettingsMeta(value: SettingsMeta | null) {
  meta = value;
  emit();
}

export const getInstalledModpack = () => installedModpack;
export function setInstalledModpack(value: string | null) {
  if (value === installedModpack) return;
  installedModpack = value;
  emit();
}
