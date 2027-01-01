// 로그인한 계정 정보를 모아 두는 곳. 홈의 계정 칩·메뉴, 설정의 계정 탭·왼쪽 계정 카드, 로그아웃 확인 창(React)과
// 옛 홈 코드(src/lib/play/playFlow.ts: 플레이 버튼이 로그인 여부를 본다)가 같이 쓴다. UUID는 비밀 값이 아니라 보여 줘도 된다.
// 계정 여러 개(J, Rust account/auth.rs): 저장된 계정 목록(최대 5개) 중 하나가 지금 계정이다.
import { invoke } from './tauri';
import { showToast } from './toast';
import type { AuthStatus, LoginResult } from '../bridge/types';

export interface SavedAccount {
  id: string; // UUID
  name: string | null;
}
interface AccountList {
  active: string | null;
  list: SavedAccount[];
}
export const MAX_ACCOUNTS = 5; // Rust auth::MAX_ACCOUNTS와 같다

export interface AccountState {
  name: string | null; // 로그인하지 않았으면 null
  uuid: string | null;
  skin: { img: HTMLImageElement; slim: boolean } | null; // 받아 온 스킨 그림 (없으면 사람 모양 아이콘)
  loginRunning: boolean; // 로그인 창이 열려 있는 동안 어느 쪽 버튼도 또 누르지 않게 막는다
  logoutSeq: number; // 로그아웃 확인 창을 열 때마다 올라간다
  logoutTarget: { id: string | null; name: string | null } | null; // 로그아웃할 계정 (확인 창을 연 순간의 것, id가 null이면 지금 계정)
  accounts: SavedAccount[]; // 저장된 계정 모두 (지금 계정 포함)
  skinSeq: number; // 스킨 바꾸기 창을 열 때마다 올라간다 (dialogs/SkinDialog)
}

let state: AccountState = { name: null, uuid: null, skin: null, loginRunning: false, logoutSeq: 0, logoutTarget: null, accounts: [], skinSeq: 0 };
const listeners = new Set<() => void>();
function set(patch: Partial<AccountState>) {
  state = { ...state, ...patch };
  listeners.forEach((fn) => fn());
}
export function subscribeAccount(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export const getAccount = () => state;

let skinRequest = 0; // 늦게 도착한 옛 결과가 새 결과를 덮어쓰지 않게 번호를 붙인다
// 스킨은 얼굴(홈·설정 카드)과 캐릭터(설정)에 쓰이므로 로그인 상태가 바뀔 때마다 새로 받는다.
export async function updateSkin() {
  const request = ++skinRequest;
  if (!state.uuid) return set({ skin: null });
  try {
    const result = await window.launcher.getSkin();
    if (request !== skinRequest) return;
    // 메인 프로세스가 검사한 PNG(data URL)만 그린다.
    if (!result.ok || typeof result.dataUrl !== 'string' || !result.dataUrl.startsWith('data:image/png;base64,')) return set({ skin: null });
    const img = new Image();
    img.onload = () => {
      if (request === skinRequest) set({ skin: { img, slim: result.slim === true } });
    };
    img.onerror = () => {
      if (request === skinRequest) set({ skin: null });
    };
    img.src = result.dataUrl;
  } catch {
    if (request === skinRequest) set({ skin: null });
  }
}

let refreshRequest = 0; // 늦게 도착한 옛 결과가 새 결과를 덮어쓰지 않게 번호를 붙인다
export async function refreshAccount() {
  const request = ++refreshRequest;
  let status: AuthStatus;
  try {
    status = await window.launcher.authStatus();
  } catch {
    return; // 못 읽으면 지금 보이는 상태를 그대로 둔다
  }
  const name: string | null = status.name || null;
  let accounts: SavedAccount[] = [];
  try {
    accounts = (await invoke<AccountList>('auth_list')).list;
  } catch {
    accounts = []; // 목록을 못 읽어도 지금 계정은 보인다
  }
  if (request !== refreshRequest) return;
  set({ name, uuid: name ? status.id || null : null, accounts });
  updateSkin();
}

// 저장된 다른 계정으로 바꾼다 (게임이 켜져 있거나 받는 중이면 Rust가 거부한다)
export async function switchAccount(a: SavedAccount) {
  try {
    const r = await invoke<{ ok: boolean; error?: string }>('auth_switch', { id: a.id });
    if (!r.ok) return showToast(r.error ?? '계정을 바꾸지 못했어요.', true);
    await refreshAccount();
    showToast(`${a.name ?? '그'} 계정으로 바꿨어요.`);
  } catch {
    showToast('계정을 바꾸지 못했어요.', true);
  }
}

export async function doLogin() {
  if (state.loginRunning) return;
  set({ loginRunning: true });
  try {
    const r = await invoke<LoginResult>('auth_login');
    if (!r.ok && !r.cancelled) showToast(r.error ?? '로그인하지 못했어요.', true);
    await refreshAccount();
  } catch {
    showToast('로그인하지 못했어요.', true);
  } finally {
    set({ loginRunning: false });
  }
}

// 로그아웃 버튼은 바로 로그아웃하지 않고 확인 창을 띄운다 (창은 dialogs/LogoutDialog.tsx). target이 없으면 지금 계정.
// 지금 계정도 여는 순간에 적어 둔다: 그 뒤에 다시 읽어도 로그아웃할 계정과 창의 이름이 바뀌지 않게
export const requestLogout = (target?: SavedAccount) => set({ logoutSeq: state.logoutSeq + 1, logoutTarget: target ?? (state.name ? { id: state.uuid, name: state.name } : null) });

// 스킨 바꾸기 창 열기 (K)
export const requestSkinChange = () => set({ skinSeq: state.skinSeq + 1 });

// error: 로그아웃이 안 된 이유 (됐으면 빈 글자). warning: 로그아웃은 됐지만 알려야 할 것 (없으면 빈 글자)
export async function logout(clearBrowserLogin: boolean): Promise<{ error: string; warning: string }> {
  const r = await window.launcher.logout(clearBrowserLogin, state.logoutTarget?.id ?? undefined).catch(() => null);
  await refreshAccount();
  if (!r) return { error: '로그아웃하지 못했어요. 다시 해 보세요.', warning: '' };
  return { error: r.error ?? '', warning: r.warning ?? '' };
}
