// 화면의 시작점: 기존 런처의 CSS를 같은 순서로 불러오고 React 앱을 그린다.
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
// 화면 모양: 공통 → 화면별 → 애니메이션 순서 (뒤의 규칙이 앞을 덮으므로 순서를 바꾸지 않는다)
import './styles/theme.css';
import './styles/css/base.css';
import './styles/css/layout.css';
import './styles/css/components.css';
import './styles/css/home.css';
import './styles/css/dialogs.css';
import './styles/css/mods.css';
import './styles/css/screenshots.css';
import './styles/css/patchnotes.css';
import './styles/css/log.css';
import './styles/css/settings.css';
import './styles/css/glass.css';
import './styles/css/motion.css';
// Tauri에서만 필요한 것(직접 그리는 창 버튼 등)
import './styles/css/tauri.css';
// 새로 만든 화면(인스턴스·모드팩)
import './styles/css/instances.css';
import './styles/css/ihome.css';
import './styles/css/setup.css';
import './styles/css/servers.css';
import './styles/css/shell/01-frame.css'; // 화면 틀: 9개 파일을 번호 순서대로
import './styles/css/shell/02-home.css';
import './styles/css/shell/03-instances.css';
import './styles/css/shell/04-find-cards.css';
import './styles/css/shell/05-news.css';
import './styles/css/shell/06-empty.css';
import './styles/css/shell/07-find-list.css';
import './styles/css/shell/08-pack-detail.css';
import './styles/css/shell/09-content.css';
import './styles/css/isettings.css';
import './styles/css/settings-page.css'; // 전체 설정 (새 한 장 화면)
import App from './App';
import { launcher } from './bridge/launcher';
import ErrorBoundary, { AppCrash } from './components/ErrorBoundary';

// 화면 오류를 모아 둔다 (시험할 때 window.__errs로 읽는다. 문제 보고에도 쓸 수 있다).
const errs: string[] = [];
(window as unknown as { __errs: string[] }).__errs = errs;
window.addEventListener('error', (e) => errs.push(String(e.message)));
window.addEventListener('unhandledrejection', (e) => errs.push(String((e.reason && e.reason.message) || e.reason)));

// 기존 화면 코드가 쓰는 창구를 React보다 먼저 열어 둔다.
window.launcher = launcher;
// 저장된 화면 확대(theme.js)를 창에 적용한다 (창구가 생긴 뒤에야 보낼 수 있다)
window.launcherAccess.applyZoom();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ErrorBoundary fallback={<AppCrash />}>
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
