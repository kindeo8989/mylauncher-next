// 런처 화면 전체: 제목 줄 + 사이드바 + 페이지들 + 창(dialog)들.
// 화면 이동 규칙은 기존 런처(js/nav.js)와 같다: 뒤로/앞으로(Alt+←/→, 마우스 옆 버튼), F5 새로고침, 열린 창은 뒤로 가기로 먼저 닫는다.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AppContext, type AppApi } from './app/AppContext';
import { PAGES, pushPage, type PageHistory, type PageName } from './app/pages';
import { startPlay, refreshHome, setSetupShowing } from './lib/playFlow';
import { emit } from '@tauri-apps/api/event';
import { inTauri } from './lib/tauri';
import { closeDialog, sleep, startSpin, stopSpin, topDialog } from './lib/ui';
import TitleBar from './layout/TitleBar';
import Sidebar from './layout/Sidebar';
import HomePage from './pages/HomePage';
import InstancesPage from './pages/InstancesPage';
import FindPage from './pages/FindPage';
import PatchnotesPage from './pages/PatchnotesPage';
import LogPage from './pages/LogPage';
import SettingsPage from './pages/SettingsPage';
import NewsDialogs from './dialogs/NewsDialogs';
import { startNews } from './lib/newsStore';
import { startUpdateWatch } from './lib/playStore';
import { startPackWatch } from './lib/packTaskStore';
import { runNetCheck, startServerStatus } from './lib/statusStores';
import WhatsnewDialog from './dialogs/WhatsnewDialog';
import LogoutDialog from './dialogs/LogoutDialog';
import MemoryDialog from './dialogs/MemoryDialog';
import BackupDialog from './dialogs/BackupDialog';
import CrashDialog from './dialogs/CrashDialog';
import QuickFind from './components/QuickFind';
import SetupWizard, { loadSetupMode, type SetupMode } from './pages/SetupWizard';

export default function App() {
  const [history, setHistory] = useState<PageHistory>({ list: ['home'], index: 0 });
  const [dialogOpen, setDialogOpen] = useState(false);
  // 처음 켤 때 설정 화면 (처음 쓰는 사람: 세 단계, 업데이트한 사람: 외관만). 런처 화면은 그 아래에서 평소처럼 준비된다.
  const [setupMode, setSetupMode] = useState<SetupMode>('none');
  useEffect(() => {
    loadSetupMode().then(setSetupMode);
  }, []);
  useEffect(() => setSetupShowing(setupMode !== 'none'), [setupMode]);
  const page = history.list[history.index];
  const pageRef = useRef(page);
  pageRef.current = page;
  const refreshers = useRef(new Map<PageName, () => Promise<unknown> | void>());
  const refreshRef = useRef<HTMLButtonElement>(null);

  const showPage = useCallback((name: PageName) => {
    // 포커스는 그대로 둔다: 키보드 사용자가 화면을 옮긴 뒤에도 사이드바의 제자리에서 이어서 움직일 수 있게
    // (마우스로 누른 버튼에는 :focus-visible 규칙이라 테두리가 보이지 않는다)
    if (pageRef.current === name) return;
    setHistory((h) => pushPage(h, name));
  }, []);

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
  // 런처 자신의 업데이트 상태 (홈 알약·사이드바 점·설정 > 업데이트)
  useEffect(() => startUpdateWatch(), []);
  // 모드팩 설치 진행 (제목 줄 받는 중 창)
  useEffect(() => startPackWatch(), []);
  // 서버 상태는 켤 때 바로 확인하고 30초마다 다시 확인한다. 연결 진단도 켤 때 한 번 한다 (그 뒤에는 누를 때만)
  useEffect(() => startServerStatus(), []);
  useEffect(() => {
    runNetCheck();
  }, []);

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

  // 홈 등장 연출은 앱을 켤 때 한 번만: 다른 화면에 한 번 가면 표시를 붙여 둔다 (motion.css "움직임 조정" 층)
  useEffect(() => {
    if (page !== 'home') document.documentElement.classList.add('home-intro-done');
  }, [page]);

  // 화면이 바뀐 뒤 그 화면이 할 일(목록 다시 읽기 등)을 기존 화면 코드에 알린다.
  const firstPage = useRef(true);
  useEffect(() => {
    if (firstPage.current) {
      firstPage.current = false;
      return;
    }
  }, [page]);

  // 창(dialog)이 열리고 닫힐 때 뒤로/앞으로 버튼 상태를 다시 계산한다.
  useEffect(() => {
    const update = () => setDialogOpen(Boolean(topDialog()));
    const observer = new MutationObserver(update);
    document.querySelectorAll('dialog').forEach((d) => observer.observe(d, { attributes: true, attributeFilter: ['open'] }));
    return () => observer.disconnect();
  }, []);

  // 뒤로: 열린 작은 메뉴나 창이 있으면 그것부터 닫고(Esc와 같다), 없으면 이전 화면으로.
  const goBack = useCallback(() => {
    // 열린 작은 메뉴(React)가 있으면 먼저 Esc로 닫는다
    if (document.querySelector('[aria-haspopup="menu"][aria-expanded="true"]')) {
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      return;
    }
    const dialog = topDialog();
    if (dialog) {
      closeDialog(dialog);
      return;
    }
    setHistory((h) => (h.index > 0 ? { ...h, index: h.index - 1 } : h));
  }, []);

  const goForward = useCallback(() => {
    if (topDialog()) return;
    setHistory((h) => (h.index < h.list.length - 1 ? { ...h, index: h.index + 1 } : h));
  }, []);

  // 새로고침: 창을 통째로 다시 열지 않고(게임 받는 중인 진행과 로그가 사라지므로), 지금 보는 화면의 정보를 다시 불러온다.
  const refreshCurrentPage = useCallback(async () => {
    const button = refreshRef.current;
    if (!button || button.classList.contains('spinning')) return; // 이미 하는 중
    startSpin(button);
    const startedAt = Date.now();
    try {
      await refreshers.current.get(pageRef.current)?.();
      if (pageRef.current === 'home') await refreshHome();
      // 다시 불러올 것이 없는 화면도 눌렀다는 느낌은 주려고 아이콘을 잠깐 돌린다
      const rest = 500 - (Date.now() - startedAt);
      if (rest > 0) await sleep(rest);
    } catch {
      // 각 화면이 오류를 직접 보여 준다
    } finally {
      stopSpin(button);
    }
  }, []);

  // 키보드(Alt+←/→, F5)와 마우스 옆 버튼(3번 뒤로, 4번 앞으로)
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
        event.preventDefault();
        if (event.key === 'ArrowLeft') goBack();
        else goForward();
      } else if (event.key === 'F5') {
        event.preventDefault();
        refreshCurrentPage();
      } else if (import.meta.env.DEV && event.key === 'F6') {
        // 개발할 때만(배포판에는 없음): 홈 등장 연출 다시 보기. 앱을 다시 켜지 않고 애니메이션을 확인하려고 둔다.
        event.preventDefault();
        showPage('home');
        document.documentElement.classList.remove('home-intro-done');
        requestAnimationFrame(() => {
          const home = document.querySelector<HTMLElement>('[data-page="home"]');
          if (!home) return;
          home.hidden = true; // 숨겼다 다시 보이면 CSS 애니메이션이 처음부터 다시 돈다
          void home.offsetWidth;
          home.hidden = false;
        });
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

  const api = useMemo<AppApi>(() => ({ page, showPage, registerRefresh }), [page, showPage, registerRefresh]);

  return (
    <AppContext.Provider value={api}>
      <TitleBar
        canBack={history.index > 0 || dialogOpen}
        canForward={!dialogOpen && history.index < history.list.length - 1}
        onBack={goBack}
        onForward={goForward}
        onRefresh={refreshCurrentPage}
        refreshRef={refreshRef}
      />
      <div className="app" id="app">
        <Sidebar page={page} onNav={showPage} />
        <main className="content">
          <HomePage active={page === 'home'} />
          <InstancesPage active={page === 'instances'} />
          <FindPage active={page === 'find'} />
          <PatchnotesPage active={page === 'patchnotes'} />
          <LogPage active={page === 'log'} />
          <SettingsPage active={page === 'settings'} />
        </main>
      </div>
      <NewsDialogs />
      <WhatsnewDialog />
      <LogoutDialog />
      
      
      <MemoryDialog />
      <BackupDialog />
      
      <CrashDialog />
      <QuickFind showPage={showPage} />
      {setupMode !== 'none' && <SetupWizard mode={setupMode} onDone={() => setSetupMode('none')} />}
    </AppContext.Provider>
  );
}
