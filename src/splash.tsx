// 켤 때 업데이트를 확인하는 동안 보이는 작은 시작 창 (기존 런처 splash.html·splash.js를 옮김).
// Rust 쪽이 'splash:status' 이벤트로 { text, percent }를 보내 주면 글자와 막대를 바꾼다.
import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { listen } from '@tauri-apps/api/event';
import './styles/theme.css';
import './styles/css/splash.css';
import './styles/css/tauri.css';
import { inTauri } from './lib/tauri';
import { cleanSplashImage } from './lib/settings/launchLook';

interface Status {
  text?: string;
  percent?: number;
}

// 시작 화면 그림: 설정 › 홈 › 시작 화면이 켜져 있고 홈 배경의 멈춘 그림이 기억돼 있을 때만 (같은 출처라 같은 localStorage). 못 읽거나 깨졌으면 null → 기본 모양
function savedImage(): string | null {
  try {
    return localStorage.getItem('splashBg') === 'on' ? cleanSplashImage(localStorage.getItem('splashImage')) : null;
  } catch {
    return null;
  }
}

function Splash() {
  const [image, setImage] = useState<string | null>(savedImage);
  const [text, setText] = useState('시작하는 중...');
  const [percent, setPercent] = useState<number | null>(null);
  useEffect(() => {
    if (!inTauri) return;
    const off = listen<Status>('splash:status', ({ payload }) => {
      if (typeof payload.text === 'string') setText(payload.text);
      setPercent(typeof payload.percent === 'number' ? Math.max(0, Math.min(100, payload.percent)) : null);
    });
    return () => {
      off.then((u) => u());
    };
  }, []);
  const known = percent !== null;
  return (
    <main className={image ? 'splash has-image' : 'splash'} data-tauri-drag-region>
      {image && <img className="splash-bg" src={image} alt="" onError={() => setImage(null)} />}
      <svg className="splash-logo" viewBox="0 0 48 48" width="48" height="48" aria-hidden="true">
        <path d="M24 5 43 24 24 43 5 24Z" fill="none" stroke="currentColor" strokeWidth="3" strokeLinejoin="round" />
        <path d="M24 15 33 24 24 33 15 24Z" fill="currentColor" />
      </svg>
      <h1>MyLauncher</h1>
      <p className="splash-text" role="status">
        {text}
      </p>
      <div
        className={known ? 'splash-bar is-determinate' : 'splash-bar'}
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={known ? percent : undefined}
      >
        <div className="splash-bar-fill" style={known ? { width: `${percent}%` } : undefined}></div>
      </div>
    </main>
  );
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <Splash />
  </StrictMode>,
);
