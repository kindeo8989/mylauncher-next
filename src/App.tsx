// 런처 화면 전체: 위쪽 메뉴 줄 + 페이지들 + 창(dialog)들.
// 화면 이동 규칙은 기존 런처(js/nav.js)와 같다: 뒤로/앞으로(Alt+←/→, 마우스 옆 버튼), F5 새로고침, 열린 창은 뒤로 가기로 먼저 닫는다.
import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AppContext, type AppApi } from './app/AppContext';
import { PAGES, pushPage, type PageHistory, type PageName } from './app/pages';
import { startPlay, refreshHome, setSetupShowing } from './lib/play/playFlow';
import { emit } from '@tauri-apps/api/event';
import { inTauri } from './lib/tauri';
import { showToast } from './lib/toast';
import { closeDialog, guardBusyDialogs, isTyping, topDialog } from './lib/ui';
import TopBar from './layout/TopBar';
import HomePageBody from './pages/HomePage';
import InstancesPageBody from './pages/InstancesPage';
import ServersPageBody from './pages/ServersPage';
import { startServers } from './lib/play/serverStore';
import FindPageBody from './pages/FindPage';
import NewsPageBody from './pages/NewsPage';
import LogPageBody from './pages/LogPage';
import SettingsPageBody from './pages/SettingsPage';
import { startNews } from './lib/news/newsStore';
import { getPlayActions, getPlayView, startUpdateWatch } from './lib/play/playStore';
import { startInstances, useInstances } from './lib/instances/instancesStore';
import { useLookSync } from './lib/settings/lookSync';
import { useSeasonSync } from './lib/settings/seasonSync';
import { startTimeWatch } from './lib/settings/timeStore';
import { startUpdateChecks } from './lib/updateStore';
import TempFolderDialog from './dialogs/TempFolderDialog';
import { startNewsFeed } from './lib/news/newsFeed';
import { startPackWatch } from './lib/instances/packTaskStore';
import { startMemoryWarnings } from './lib/play/memoryWatch';
import { startFriendPlayWatch } from './lib/friendPlay';
import { startServerWakeWatch } from './lib/play/serverWake';
import { runNetCheck, startServerStatus } from './lib/statusStores';
import WhatsnewDialog from './dialogs/WhatsnewDialog';
import DedupOfferDialog from './dialogs/DedupOfferDialog';
import LogoutDialog from './dialogs/LogoutDialog';
import ConfirmDialog from './dialogs/ConfirmDialog';
import MemoryDialog from './dialogs/MemoryDialog';
import BackupDialog from './dialogs/BackupDialog';
import CrashDialog from './dialogs/CrashDialog';
import MalwareDialog from './dialogs/MalwareDialog';
import BisectDialog from './dialogs/BisectDialog';
import ConflictDialog from './dialogs/ConflictDialog';
import SkinDialog from './dialogs/SkinDialog';
import FirstRamDialog from './dialogs/FirstRamDialog';
import ImportDialog from './dialogs/ImportDialog';
import RestoreDialog from './dialogs/RestoreDialog';
import ShareCodeDialog from './dialogs/ShareCodeDialog';
import Toast from './components/Toast';
import QuickFind from './components/QuickFind';
import SetupWizard, { loadSetupMode } from './pages/SetupWizard';
import { watchDialogClose } from './lib/escGuard';
import { startFocusKeeper } from './lib/focusKeeper';
import { retryOnVisit, startNetImages } from './lib/netImages';
import { useSetupGate } from './lib/setupGate';

// 큰 화면들은 화면을 바꿀 때 active가 바뀐 두 화면만 다시 그린다 (나머지 다섯은 그대로 둔다. 느린 PC에서 메뉴 반응이 빨라진다)
const HomePage = memo(HomePageBody);
const InstancesPage = memo(InstancesPageBody);
const ServersPage = memo(ServersPageBody);
const FindPage = memo(FindPageBody);
const NewsPage = memo(NewsPageBody);
const LogPage = memo(LogPageBody);
const SettingsPage = memo(SettingsPageBody);

export default function App() {
  const [history, setHistory] = useState<PageHistory>({ list: ['home'], index: 0 });
  // 처음 켤 때 설정 화면 (처음 쓰는 사람: 세 단계, 업데이트한 사람: 외관만). 떠 있는 동안 화면들은 그리지 않는다 (lib/setupGate.ts)
  const { mode: setupMode, known: setupKnown, askImport, showPages, leaving, leave: leaveSetup, finish: finishSetup } = useSetupGate(loadSetupMode);
  useEffect(() => setSetupShowing(setupMode !== 'none', setupMode === 'full'), [setupMode]);
  const page = history.list[history.index];
  const pageRef = useRef(page);
  pageRef.current = page;
  const refreshers = useRef(new Map<PageName, () => Promise<unknown> | false | void>());
  const refreshing = useRef(false);

  const showPage = useCallback((name: PageName) => {
    // 포커스는 그대로 둔다: 키보드 사용자가 화면을 옮긴 뒤에도 메뉴의 제자리에서 이어서 움직일 수 있게
    // (마우스로 누른 버튼에는 :focus-visible 규칙이라 테두리가 보이지 않는다)
    if (pageRef.current === name) return;
    setHistory((h) => pushPage(h, name));
  }, []);

  // 위쪽 메뉴: 이미 보고 있는 화면을 다시 누르면 그 화면의 처음(목록)으로
  const navTo = useCallback(
    (name: PageName) => {
      if (pageRef.current === name) window.dispatchEvent(new CustomEvent('mylauncher:back', { detail: name, cancelable: true }));
      else showPage(name);
    },
    [showPage],
  );

  const registerRefresh = useCallback<AppApi['registerRefresh']>((name, fn) => {
    refreshers.current.set(name, fn);
    return () => {
      if (refreshers.current.get(name) === fn) refreshers.current.delete(name);
    };
  }, []);

  // 기존 화면 코드가 부르는 showPage를 React 화면 이동으로 잇고, 화면 모양이 다 그려진 뒤 기존 화면 코드를 불러온다.
  useEffect(() => {
    window.__reactNav = { showPage: (name) => (PAGES as readonly string[]).includes(name) && showPage(name as PageName) };
    Promise.resolve()
      .then(startPlay)
      .catch((e) => console.error(e))
      .finally(() => {
        // 화면이 다 그려졌다: 켤 때 업데이트 시작 창이 떠 있으면 닫게 한다
        if (inTauri) emit('main-ready').catch(() => {});
      });
  }, [showPage]);

  // 소식(공지)은 켤 때 바로 확인하고 10분마다 다시 확인한다
  useEffect(() => startNews(), []);
  // 패치노트까지 모은 소식 (홈의 소식 판·소식 화면)
  useEffect(() => startNewsFeed(), []);
  // 인스턴스 목록 (홈의 선반·인스턴스 화면)
  useEffect(() => startInstances(), []);
  useEffect(() => startTimeWatch(), []); // 새벽·낮·저녁·밤이 바뀌는지 본다
  useLookSync(); // 고른 인스턴스·홈 배경·시간대에 맞춰 포인트 색·밝기를 맞춘다
  useSeasonSync(); // 계절 포인트 색·장식 (설정 › 홈 › 계절 효과)
  // 내 서버 목록·상태 (서버 화면, 위쪽 메뉴의 초록 점)
  useEffect(() => startServers(), []);
  // 받을 수 있는 업데이트 (위쪽 ↓)
  useEffect(() => startUpdateChecks(), []);
  // 런처 자신의 업데이트 상태 (홈 알약·사이드바 점·설정 > 업데이트)
  useEffect(() => startUpdateWatch(), []);
  // 모드팩 설치 진행 (제목 줄 받는 중 창)
  useEffect(() => startPackWatch(), []);
  useEffect(() => startMemoryWarnings(), []);
  useEffect(() => startFriendPlayWatch(), []); // 친구와 같이 하기: e4mc 주소 알림
  useEffect(() => startServerWakeWatch(), []); // 서버 켜 달라고 하기: 켜지면 알림·접속
  // 서버 상태는 켤 때 바로 확인하고 30초마다 다시 확인한다. 연결 진단도 켤 때 한 번 한다 (그 뒤에는 누를 때만)
  const { list } = useInstances();
  const server = list.some((i) => i.managed); // RPG 서버를 쓰는 사람만 서버 상태를 확인한다
  useEffect(() => (server ? startServerStatus() : undefined), [server]);
  useEffect(() => {
    runNetCheck();
  }, []);

  useEffect(() => watchDialogClose(), []); // 창을 닫은 직후의 Esc는 화면을 옮기지 않는다
  useEffect(() => startFocusKeeper(), []); // 창을 닫은 뒤 초점이 사라지면 최근 자리로
  useEffect(() => startNetImages(), []); // 못 받은 그림은 인터넷이 돌아오면 다시
  useEffect(() => retryOnVisit(), [page]);

  // Esc 키로 창을 닫을 때도 닫히는 움직임을 쓴다 (브라우저 기본 동작은 바로 닫아 버린다). 나중에 생긴 창도 같다.
  useEffect(() => {
    const onCancel = (event: Event) => {
      if (!(event.target instanceof HTMLDialogElement)) return;
      event.preventDefault();
      closeDialog(event.target);
    };
    document.addEventListener('cancel', onCancel, true);
    return () => document.removeEventListener('cancel', onCancel, true);
  }, []);

  useEffect(() => guardBusyDialogs(), []); // 복원처럼 끝나기 전에 닫히면 안 되는 창은 Esc를 거듭 눌러도 닫히지 않게

  // 뒤로: 열린 작은 메뉴나 창이 있으면 그것부터 닫고(Esc와 같다), 없으면 이전 화면으로.
  const goBack = useCallback(() => {
    // 열린 작은 메뉴(React)가 있으면 먼저 Esc로 닫는다
    if (document.querySelector('[aria-haspopup][aria-expanded="true"]')) {
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      return;
    }
    const dialog = topDialog();
    if (dialog) {
      closeDialog(dialog);
      return;
    }
    // 화면 안에서 먼저 돌아갈 곳이 있으면(모드팩 상세 → 목록) 그 화면이 막는다
    const back = Object.assign(new CustomEvent('mylauncher:back', { detail: pageRef.current, cancelable: true }), { fromHistory: true });
    if (!window.dispatchEvent(back)) return;
    setHistory((h) => (h.index > 0 ? { ...h, index: h.index - 1 } : h));
  }, []);

  const goForward = useCallback(() => {
    if (topDialog()) return;
    setHistory((h) => (h.index < h.list.length - 1 ? { ...h, index: h.index + 1 } : h));
  }, []);

  // 새로고침: 창을 통째로 다시 열지 않고(게임 받는 중인 진행과 로그가 사라지므로), 지금 보는 화면의 정보를 다시 불러온다.
  const refreshCurrentPage = useCallback(async () => {
    if (refreshing.current) return; // 이미 하는 중
    const page = pageRef.current;
    const fn = page === 'home' ? refreshHome : refreshers.current.get(page);
    refreshing.current = true;
    const slow = window.setTimeout(() => showToast('새로고침하는 중…'), 600); // 금방 끝나면 결과만 알린다
    try {
      const done = fn && (await fn()) !== false;
      showToast(done ? '새로고침했어요.' : '이 화면에는 새로고침할 것이 없어요.');
    } catch {
      showToast('새로고침하지 못했어요. 인터넷 연결을 확인해 주세요.', true);
    } finally {
      window.clearTimeout(slow);
      refreshing.current = false;
    }
  }, []);

  // 키보드(Alt+←/→, F5, Ctrl+Enter)와 마우스 옆 버튼(3번 뒤로, 4번 앞으로)
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
        event.preventDefault();
        if (event.key === 'ArrowLeft') goBack();
        else goForward();
      } else if (event.key === 'Enter' && event.ctrlKey && !event.altKey && !event.shiftKey) {
        // Ctrl+Enter: 어느 화면에서든 고른 인스턴스를 플레이
        // 글자를 적는 중이거나 처음 설정 화면이 덮고 있으면 무시한다 (모르고 게임이 켜지지 않게)
        if (topDialog() || isTyping(event.target) || document.documentElement.classList.contains('setup-open') || getPlayView()?.mainDisabled !== false) return;
        event.preventDefault();
        getPlayActions().primary();
      } else if (event.key === 'F5') {
        event.preventDefault();
        refreshCurrentPage();
      }
    };
    const onMouse = (event: MouseEvent) => {
      if (event.button !== 3 && event.button !== 4) return;
      event.preventDefault();
      if (event.button === 3) goBack();
      else goForward();
    };
    // 웹뷰 기본 동작(오른쪽 클릭 메뉴, Ctrl+R 새로고침 등)은 앱에서 쓰지 않는다
    const onContext = (event: MouseEvent) => {
      const t = event.target as HTMLElement;
      if (!t.closest('input, textarea, .log')) event.preventDefault();
    };
    document.addEventListener('keydown', onKey);
    document.addEventListener('mouseup', onMouse);
    document.addEventListener('contextmenu', onContext);
    return () => {
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('mouseup', onMouse);
      document.removeEventListener('contextmenu', onContext);
    };
  }, [goBack, goForward, refreshCurrentPage, showPage]);

  // page는 넣지 않는다: 넣으면 화면을 바꿀 때마다 이 값을 쓰는 모든 화면이 다시 그려진다 (지금 화면은 TopBar·각 화면의 active로 안다)
  const api = useMemo<AppApi>(() => ({ showPage, goBack, registerRefresh }), [showPage, goBack, registerRefresh]);

  return (
    <AppContext.Provider value={api}>
      <TopBar page={page} onNav={navTo} onRefresh={refreshCurrentPage} />
      <div className="app" id="app">
        <main className="content">
          <HomePage active={showPages && page === 'home'} early={leaving && page === 'home'} />
          <InstancesPage active={showPages && page === 'instances'} />
          <ServersPage active={showPages && page === 'servers'} />
          <FindPage active={showPages && page === 'find'} />
          <NewsPage active={showPages && page === 'news'} />
          <LogPage active={showPages && page === 'log'} />
          <SettingsPage active={showPages && page === 'settings'} />
        </main>
      </div>
      <WhatsnewDialog />
      <DedupOfferDialog />
      <LogoutDialog />
      <ConfirmDialog />
      <MemoryDialog />
      <FirstRamDialog />
      <ConflictDialog />
      <SkinDialog />
      <BackupDialog />
      <CrashDialog />
      <BisectDialog />
      <MalwareDialog />
      <ImportDialog ready={askImport} />
      <RestoreDialog />
      <ShareCodeDialog />
      <TempFolderDialog ready={setupMode === 'none' && setupKnown} />
      <Toast />
      <QuickFind showPage={showPage} />
      {setupMode !== 'none' && <SetupWizard mode={setupMode} onLeave={leaveSetup} onDone={finishSetup} />}
    </AppContext.Provider>
  );
}
