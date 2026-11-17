import { updateSkin } from './account';
import { $, logBox, clearLog } from './common';
import { refreshServerStatus } from './home-server';
import { modsView, loadModList } from './mods';
import { shaderView, loadShaders } from './shaders';
import { closeDialog, refreshNotices } from './news';
import { patchView, loadPatchNotes, positionTabSlider } from './patchnotes';
import { play, isManagedInstance, applyInstanceInfo, refreshInstalled, renderPlay, startGame, popups, isPopupOpen, closePopups } from './play';
import { loadScreenshots } from './screenshots';
import { loadSettingsScreen } from './settings';

// 기존 런처의 js/nav.js 자리. 화면 이동(뒤로/앞으로 기록, 사이드바 표시)은 React(App.tsx)가 맡고,
// 여기서는 다른 화면 코드가 부르던 이름(showPage, pages, refreshNavButtons, topDialog)과 "화면을 열 때 할 일"만 남긴다.
export const pages = document.querySelectorAll('.page');

// 다른 화면 코드가 부르는 화면 이동: React에게 맡긴다. 화면이 실제로 바뀐 뒤 React가 __legacyPageShown을 부른다.
export function showPage(name) {
  window.__reactNav.showPage(name);
}

// 뒤로/앞으로 버튼 상태는 React가 창(dialog)이 열리고 닫힐 때 알아서 다시 계산한다.
export function refreshNavButtons() {}

// 열려 있는 소식·공지 창 (공지 크게보기가 전체 소식 위에 겹쳐 뜨므로 그것이 가장 위)
export function topDialog() {
  const open = [...document.querySelectorAll('dialog[open]')];
  return open.find((dialog) => dialog.id === 'notice-dialog') || open[open.length - 1] || null;
}

// 화면이 바뀐 뒤 할 일 (기존 nav.js의 showPage 뒷부분과 같다)
window.__legacyPageShown = (name) => {
  if (name === 'mods') loadModList(false); // 모드 화면을 열 때마다 최신 상태로 다시 그린다
  // 모드 화면이 가려진 지금, 조용히 다시 그리느라 꺼 둔 줄 등장 효과를 다시 켠다 (다음에 열 때 줄이 하나씩 떠오르게). 검색 중이면 그대로 끈다.
  else if (!modsView.query.trim()) document.querySelector('.mods-page').classList.remove('no-stagger');
  if (name === 'settings') {
    loadSettingsScreen(); // 설정 화면을 열 때마다 저장된 값을 다시 읽는다
    updateSkin();
  }
  if (name === 'log') logBox.scrollTop = logBox.scrollHeight; // 로그 화면을 열면 맨 아래(최근 줄)를 보여 준다
  if (name === 'screenshots') loadScreenshots(); // 스크린샷은 열 때마다 폴더를 다시 읽는다
  if (name === 'patchnotes') {
    loadPatchNotes(); // 패치노트는 열 때마다 불러온다 (5분 안에는 기억해 둔 것을 쓴다)
    positionTabSlider(false); // 화면이 보이게 된 지금에야 탭 크기를 알 수 있다
  }
};

// 제목 줄 새로고침(F5): 지금 보는 화면의 정보를 다시 불러온다 (기존 nav.js refreshCurrentPage의 화면별 부분).
window.__legacyRefresh = async (current) => {
  if (current === 'home') {
    await Promise.all([refreshServerStatus(true), refreshNotices(false, true), window.launcher.checkUpdate().catch(() => {})]);
  } else if (current === 'mods') await loadModList(true);
  else if (current === 'screenshots') await loadScreenshots();
  else if (current === 'patchnotes') await loadPatchNotes(true);
  else if (current === 'settings') await loadSettingsScreen();
};

// 뒤로 가기: 열린 작은 메뉴가 있으면 먼저 닫는다 (play.js의 popups). 닫았으면 true.
window.__legacyClosePopup = () => {
  if (typeof popups !== 'undefined' && popups.some(isPopupOpen)) {
    closePopups();
    return true;
  }
  return false;
};

// 창 닫기는 기존 news.js의 closeDialog(닫히는 애니메이션, 작업 중이면 안 닫힘)를 쓴다.
window.__legacyCloseDialog = (dialog) => closeDialog(dialog);

$('log-clear').addEventListener('click', clearLog);

// ---- 인스턴스 (React 인스턴스 화면이 부른다) ----
// 고른 인스턴스가 바뀌었다: 홈의 버전 줄·설치 여부·모드 목록을 새 인스턴스 기준으로 다시 읽는다.
window.__legacyInstanceChanged = async () => {
  try {
    applyInstanceInfo(await window.launcher.getSettings()); // 모드팩 새 버전 확인은 뒤에서 이어진다
  } catch {
    // 못 읽으면 예전 글자를 그대로 둔다
  }
  // 셰이더 정보는 인스턴스마다 다르다: 옛 정보를 버리고, 셰이더 탭이 열려 있으면 바로 다시 읽는다
  patchView.entries = []; // 패치노트(모드팩 탭)도 인스턴스마다 다르다
  patchView.selected = 0;
  shaderView.data = null;
  shaderView.detail = null;
  if (modsView.filter === 'shader') loadShaders();
  await Promise.all([refreshInstalled(), loadModList(true)]);
  if (isManagedInstance()) refreshServerStatus(true); // 서버 인스턴스로 돌아왔으면 서버 상태를 바로 다시 확인
  renderPlay();
};

// 홈 서버 상태 옆 "RPG 서버로 바꾸기": 다른 인스턴스를 고른 동안 서버 인스턴스로 바로 돌아간다.
$('server-return').addEventListener('click', async () => {
  if (play.running) return; // 게임을 받는 중·실행 중에는 바꾸지 않는다
  const button = $('server-return');
  button.disabled = true;
  try {
    const r = await window.launcher.selectInstance('rpg-server');
    if (r && r.ok) await window.__legacyInstanceChanged();
  } catch {
    // 못 바꾸면 그대로 둔다. 인스턴스 버튼으로 다시 고를 수 있다
  }
  button.disabled = false;
});

// 인스턴스 화면의 "플레이": 홈의 플레이 버튼을 누른 것과 똑같이 동작한다 (로그인·받기·업데이트 판단을 그대로 쓴다).
// mode가 'update'이면(서버 모드 업데이트 버튼) 로그인 없이 받기만 한다. 로그인 창을 띄우지 않는다.
window.__legacyStartGame = async (mode) => {
  await window.__legacyInstanceChanged();
  if (mode === 'update') {
    startGame('update');
    return;
  }
  $('play-main').click();
};
