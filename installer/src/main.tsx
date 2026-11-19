// 설치 프로그램 화면의 시작점. 색은 런처의 theme.css(어두운 기본 테마)를 그대로 쓴다.
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '../../src/styles/theme.css';
import './installer.css';
import { App } from './App';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
