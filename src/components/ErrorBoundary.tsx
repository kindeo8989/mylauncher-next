// 화면 안전망: 안쪽을 그리다 오류가 나면 그 자리에만 fallback을 보여 준다 (없으면 React가 런처 화면 전체를 지운다).
// 앱 전체(main.tsx의 AppCrash)와 인터넷에서 온 글(lib/richText.tsx)을 감싼다.
import { Component, type ReactNode } from 'react';
import WindowControls from '../layout/WindowControls';

export default class ErrorBoundary extends Component<{ fallback: ReactNode; children: ReactNode }, { bad: boolean }> {
  state = { bad: false };
  static getDerivedStateFromError() {
    return { bad: true };
  }
  componentDidCatch(error: unknown) {
    // 잡힌 오류는 window의 error로 가지 않으므로 여기서 모아 둔다 (main.tsx의 __errs)
    (window as unknown as { __errs?: string[] }).__errs?.push(String((error as Error)?.message ?? error));
  }
  render() {
    return this.state.bad ? this.props.fallback : this.props.children;
  }
}

// 런처 화면 전체가 멈췄을 때. 제목 줄도 화면이 그리므로 창을 옮기고 닫을 수 있게 여기서 다시 그린다
export function AppCrash() {
  return (
    <div className="app-crash">
      <header className="top" data-tauri-drag-region>
        <span className="top-name" data-tauri-drag-region>
          MyLauncher
        </span>
        <span className="top-space" data-tauri-drag-region></span>
        <WindowControls />
      </header>
      <div className="cv-empty" role="alert">
        <h2>화면을 그리다가 문제가 생겼어요</h2>
        <p className="versions">설치한 게임과 설정은 그대로예요. 화면을 다시 열어 주세요.</p>
        <button type="button" className="secondary-button" onClick={() => window.location.reload()}>
          화면 다시 열기
        </button>
      </div>
    </div>
  );
}
