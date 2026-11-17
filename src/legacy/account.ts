import { $ } from './common';
import { closeDialog } from '../lib/ui';
import { play, renderPlay } from './play';

// ---- 계정과 스킨 ----
// 설정 > 계정 탭과 홈의 계정 칩에 같은 정보를 보여 준다 (UUID는 비밀 값이 아니라 보여 줘도 된다).
const settingsLogin = $('settings-login');
const settingsLogout = $('settings-logout');

let currentUuid: string | null = null; // 지금 로그인한 계정의 UUID (스킨을 받을 때 쓴다)

function showAccount(name: string, uuid: string | null = null) {
  currentUuid = name ? uuid : null;
  play.account = name || null;
  $('settings-account-name').textContent = name || '로그인 안 함';
  $('settings-account-uuid').textContent = uuid || '-';
  // 로그인 전에는 빈 칸("UUID -")이 고장 난 정보처럼 보여서 이름표와 함께 숨긴다
  $('settings-account-uuid').hidden = !name;
  $('settings-account-uuid-label').hidden = !name;
  $('settings-account-name-label').hidden = !name;
  $('settings-account-note').hidden = Boolean(name);
  settingsLogin.hidden = Boolean(name);
  settingsLogout.hidden = !name;
  // 설정 왼쪽 메뉴 맨 위의 계정 미니 카드
  $('settings-chip-name').textContent = name || '로그인 안 함';
  $('settings-chip-sub').textContent = name ? 'Microsoft 계정' : '로그인이 필요해요';
  $('settings-account-chip').classList.toggle('signed-in', Boolean(name));
  // 홈의 계정 칩
  $('account-name').textContent = name || '로그인 안 함';
  // 로그인 전에는 이름 칸의 "로그인 안 함" 한 줄만 (로그인 안내는 오른쪽 버튼이 한다)
  $('account-sub').textContent = name ? 'Microsoft 계정' : '';
  $('account-sub').hidden = !name;
  $('account-menu-login').hidden = Boolean(name);
  $('account-menu-logout').hidden = !name;
  renderPlay();
  // 스킨은 얼굴(홈)과 캐릭터(설정)에 쓰이므로 로그인 상태가 바뀔 때마다 새로 그린다.
  updateSkin();
}

// 스킨 정면 그림(16x32 도트)을 그린다. 아래층(얼굴·몸·팔·다리)을 먼저, 위층(모자·옷)을 그 위에 겹친다.
// 옛 형식(64x32)은 왼팔·왼다리가 따로 없어서 오른쪽을 뒤집어 쓰고, 위층 옷도 없다. slim은 팔이 3칸인 가는 팔이다.
const skinBox = $('skin-box');
const skinCanvas = $('skin-canvas');

// 옛 형식(64x32) 스킨은 모자 층에 투명한 부분이 하나도 없으면 검은 바탕이 칠해진 것이라서, 마인크래프트 본편처럼 모자 층을 쓰지 않는다.
// (그냥 겹쳐 그리면 얼굴이 통째로 까맣게 가려진다.) 새 형식(64x64)은 항상 쓴다.
export function overlayUsable(img: HTMLImageElement) {
  if (img.height !== 32) return true;
  const probe = document.createElement('canvas');
  probe.width = 64;
  probe.height = 32;
  const ctx = probe.getContext('2d', { willReadFrequently: true })!;
  ctx.drawImage(img, 0, 0);
  const { data } = ctx.getImageData(32, 0, 32, 32);
  for (let i = 3; i < data.length; i += 4) if (data[i] < 128) return true;
  return false;
}

function drawSkin(img: HTMLImageElement, slim: boolean) {
  const ctx = skinCanvas.getContext('2d')!;
  ctx.imageSmoothingEnabled = false;
  ctx.clearRect(0, 0, 16, 32);
  const legacy = img.height === 32;
  const arm = slim ? 3 : 4;
  const part = (sx: number, sy: number, sw: number, sh: number, dx: number, dy: number, flip = false) => {
    ctx.save();
    if (flip) {
      ctx.translate(dx + sw, dy);
      ctx.scale(-1, 1);
      ctx.drawImage(img, sx, sy, sw, sh, 0, 0, sw, sh);
    } else {
      ctx.drawImage(img, sx, sy, sw, sh, dx, dy, sw, sh);
    }
    ctx.restore();
  };
  const rightArmX = slim ? 1 : 0;
  part(8, 8, 8, 8, 4, 0); // 얼굴
  part(20, 20, 8, 12, 4, 8); // 몸
  part(44, 20, arm, 12, rightArmX, 8); // 오른팔 (그림에서는 왼쪽)
  part(4, 20, 4, 12, 4, 20); // 오른다리
  if (legacy) {
    part(44, 20, arm, 12, 12, 8, true);
    part(4, 20, 4, 12, 8, 20, true);
  } else {
    part(36, 52, arm, 12, 12, 8); // 왼팔
    part(20, 52, 4, 12, 8, 20); // 왼다리
  }
  if (overlayUsable(img)) part(40, 8, 8, 8, 4, 0); // 모자(얼굴 위층)
  if (!legacy) {
    part(20, 36, 8, 12, 4, 8); // 윗옷
    part(44, 36, arm, 12, rightArmX, 8); // 오른쪽 소매
    part(52, 52, arm, 12, 12, 8); // 왼쪽 소매
    part(4, 36, 4, 12, 4, 20); // 오른쪽 바지
    part(4, 52, 4, 12, 8, 20); // 왼쪽 바지
  }
}

// 8x8 얼굴: 얼굴 위에 모자(투명 부분은 그대로 비친다)를 겹쳐 그린다.
// 홈의 계정 칩과 설정 왼쪽 메뉴의 계정 카드에 같은 얼굴을 그린다.
const FACE_SPOTS = [
  ['account-face', 'account-face-icon'],
  ['settings-face', 'settings-face-icon'],
];

function drawFace(img: HTMLImageElement) {
  for (const [canvasId] of FACE_SPOTS) {
    const ctx = $(canvasId).getContext('2d')!;
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, 8, 8);
    ctx.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8);
    if (overlayUsable(img)) ctx.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8);
  }
}

function showFace(visible: boolean) {
  for (const [canvasId, iconId] of FACE_SPOTS) {
    $(canvasId).hidden = !visible;
    $(iconId).hidden = visible;
  }
}
// 시작할 때 한 번 (src/legacy/index.ts가 모든 파일을 불러온 뒤에 부른다)
export function startAccount() {
  showFace(false);
}

let skinRequest = 0; // 늦게 도착한 옛 결과가 새 결과를 덮어쓰지 않게 번호를 붙인다
export async function updateSkin() {
  const request = ++skinRequest;
  if (!currentUuid) {
    skinBox.hidden = true;
    showFace(false);
    return;
  }
  try {
    const result = await window.launcher.getSkin();
    if (request !== skinRequest) return;
    // 메인 프로세스가 검사한 PNG(data URL)만 그린다.
    if (!result.ok || typeof result.dataUrl !== 'string' || !result.dataUrl.startsWith('data:image/png;base64,')) {
      skinBox.hidden = true;
      showFace(false);
      return;
    }
    const img = new Image();
    img.onload = () => {
      if (request !== skinRequest) return;
      drawSkin(img, result.slim === true);
      skinBox.hidden = false;
      drawFace(img);
      showFace(true);
    };
    img.onerror = () => {
      skinBox.hidden = true;
      showFace(false);
    };
    img.src = result.dataUrl;
  } catch {
    if (request === skinRequest) {
      skinBox.hidden = true;
      showFace(false);
    }
  }
}

export async function refreshAccount() {
  const status = await window.launcher.authStatus();
  showAccount(status.name, status.id);
}

export let loginRunning = false;
export async function doLogin() {
  // 로그인 창이 열려 있는 동안 어느 쪽 버튼도 또 누르지 않게 막는다.
  if (loginRunning) return;
  loginRunning = true;
  settingsLogin.disabled = true;
  renderPlay();
  try {
    await window.launcher.login();
    await refreshAccount();
  } finally {
    loginRunning = false;
    settingsLogin.disabled = false;
    renderPlay();
  }
}

// 로그아웃 버튼은 바로 로그아웃하지 않고 확인 창을 띄운다. "계정 기록도 지우기"는 열 때마다 꺼진 상태로 시작한다.
const logoutDialog = $('logout-dialog');
export function doLogout() {
  $('logout-clear-browser').checked = false;
  logoutDialog.showModal();
}

$('logout-cancel').addEventListener('click', () => closeDialog(logoutDialog));
$('logout-ok').addEventListener('click', async () => {
  const clearBrowserLogin = $('logout-clear-browser').checked === true;
  $('logout-ok').disabled = true;
  try {
    await window.launcher.logout(clearBrowserLogin);
    await closeDialog(logoutDialog);
    await refreshAccount();
  } finally {
    $('logout-ok').disabled = false;
  }
});

settingsLogin.addEventListener('click', doLogin);
settingsLogout.addEventListener('click', doLogout);
