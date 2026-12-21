// 화면의 시작점: 기존 런처의 CSS를 같은 순서로 불러오고 React 앱을 그린다.
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
// 화면 모양(CSS). 뒤에 오는 파일이 앞을 덮는다 — 줄 순서를 바꾸면 모양이 바뀐다.
//   theme.css 색·크기 변수(모든 파일이 씀) · base 기본 글자·버튼 · layout 사이드바+내용 틀 · components 공통 부품
//   home 홈 사진 · dialogs 대화상자 · mods 모드 화면 · screenshots 사진 · patchnotes 패치노트 · log 로그 화면
//   settings-parts 설정 부품(타일·슬라이더·선택 목록) · glass 사진 없는 화면의 표면 · motion 움직임 · tauri 창 버튼
//   instances 인스턴스 목록·새 인스턴스 · instance-home 인스턴스 화면(+콘텐츠 틀) · setup 처음 설정 · servers 서버 화면
//   shell/01~09 화면 틀(01 틀 · 02 홈 · 03 인스턴스 · 04~08 찾기·소식·빈 화면·모드팩 상세 · 09 받기)
//   instance-settings 인스턴스 설정 · settings-page 전체 설정 화면(.sp)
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
import './styles/css/settings-parts.css';
import './styles/css/glass.css';
import './styles/css/motion.css';
// Tauri에서만 필요한 것(직접 그리는 창 버튼 등)
import './styles/css/tauri.css';
// 새로 만든 화면(인스턴스·모드팩)
import './styles/css/instances.css';
import './styles/css/instance-home.css';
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
import './styles/css/instance-settings.css';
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
