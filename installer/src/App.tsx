// 설치 프로그램 화면. 위쪽 제목 줄(끌기·최소화·닫기) + 가운데 내용 + 아래쪽 버튼 줄.
// 화면 순서: 환영 → 설치 옵션 → 설치 중 → 완료. 이미 설치돼 있으면 "이미 설치됨"부터, 실패하면 "오류".
// 실제 받기·설치는 api.ts가 한다 (화면은 결과만 보여 준다).
import { useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import * as api from './api';
import type { Progress } from './api';

type Screen =
  | { name: 'loading' }
  | { name: 'welcome' }
  | { name: 'options' }
  | { name: 'installing' }
  | { name: 'done' }
  | { name: 'installed'; version: string }
  | { name: 'error'; message: string };

function closeWindow() {
  if (api.inTauri) void getCurrentWindow().close();
}

function minimize() {
  if (api.inTauri) void getCurrentWindow().minimize();
}

function mb(bytes: number) {
  return (bytes / 1_000_000).toFixed(1);
}

export function App() {
  const [screen, setScreen] = useState<Screen>({ name: 'loading' });
  const [installDir, setInstallDir] = useState('');
  const [installedBefore, setInstalledBefore] = useState(false);
  const [desktopShortcut, setDesktopShortcut] = useState(true);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);

  useEffect(() => {
    void api.detect().then((d) => {
      setInstallDir(d.installDir);
      setInstalledBefore(d.installedVersion !== null);
      setScreen(d.installedVersion ? { name: 'installed', version: d.installedVersion } : { name: 'welcome' });
    });
  }, []);

  const installing = screen.name === 'installing';
  const canCancel = installing && progress?.phase === 'download';

  async function startInstall() {
    setProgress(null);
    setConfirmOpen(false);
    setScreen({ name: 'installing' });
    try {
      const result = await api.install({ installDir, desktopShortcut }, setProgress);
      if (result === 'cancelled') closeWindow();
      else setScreen({ name: 'done' });
    } catch (e) {
      setScreen({ name: 'error', message: e instanceof Error ? e.message : String(e) });
    }
  }

  async function changeFolder() {
    const picked = await api.pickFolder(installDir);
    if (picked) setInstallDir(picked);
  }

  async function launchAndClose() {
    try {
      await api.launch();
      closeWindow();
    } catch (e) {
      setScreen({ name: 'error', message: typeof e === 'string' ? e : '런처를 켜지 못했어요.' });
    }
  }

  // 설치 중에 닫기(✕)를 누르면 바로 닫지 않고 확인 창을 띄운다
  function onClose() {
    if (installing) {
      if (canCancel) setConfirmOpen(true);
    } else closeWindow();
  }

  function quitInstall() {
    setConfirmOpen(false);
    api.cancel();
  }

  return (
    <div className="setup">
      <header className="setup-titlebar" data-tauri-drag-region>
        <span className="setup-title" data-tauri-drag-region>
          MyLauncher 설치 프로그램
        </span>
        <button type="button" className="setup-winbtn" aria-label="최소화" onClick={minimize}>
          <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
            <path d="M2 6h8" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
        <button
          type="button"
          className="setup-winbtn is-close"
          aria-label="닫기"
          onClick={onClose}
          disabled={installing && !canCancel}
          title={installing && !canCancel ? '설치를 마무리하는 중이라 지금은 닫을 수 없어요' : undefined}
        >
          <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
            <path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
      </header>

      {/* key: 화면이 바뀔 때마다 새로 그려서 들어오는 움직임이 다시 나온다 */}
      <div className="setup-screen" key={screen.name}>
        {screen.name === 'loading' && <main className="setup-body" data-tauri-drag-region />}

        {screen.name === 'welcome' && (
          <>
            <main className="setup-body" data-tauri-drag-region>
              <Brand />
            </main>
            <footer className="setup-footer">
              <button type="button" className="setup-primary" onClick={() => setScreen({ name: 'options' })} autoFocus>
                다음
              </button>
            </footer>
          </>
        )}

        {screen.name === 'options' && (
          <>
            <main className="setup-body is-form">
              <h1 className="setup-heading">설치 옵션</h1>
              <div className="setup-field">
                <span className="setup-label" id="dir-label">
                  설치 폴더
                </span>
                <div className="setup-path-row">
                  <output className="setup-path" aria-labelledby="dir-label" title={installDir}>
                    {installDir}
                  </output>
                  <button
                    type="button"
                    className="setup-secondary"
                    onClick={changeFolder}
                    disabled={installedBefore}
                    title={installedBefore ? '이미 설치된 폴더에 다시 설치해요' : undefined}
                  >
                    변경
                  </button>
                </div>
                {installedBefore && <p className="setup-hint">이미 설치된 폴더에 다시 설치해요. 게임 파일과 설정은 그대로예요.</p>}
              </div>
              <label className="setup-check">
                <input type="checkbox" checked={desktopShortcut} onChange={(e) => setDesktopShortcut(e.target.checked)} />
                <span>바탕화면에 바로가기 만들기</span>
              </label>
            </main>
            <footer className="setup-footer">
              {!installedBefore && (
                <button type="button" className="setup-ghost" onClick={() => setScreen({ name: 'welcome' })}>
                  이전
                </button>
              )}
              <button type="button" className="setup-primary" onClick={startInstall} autoFocus>
                설치
              </button>
            </footer>
          </>
        )}

        {screen.name === 'installing' && (
          <>
            <main className="setup-body" data-tauri-drag-region>
              <h1 className="setup-heading">MyLauncher 설치 중</h1>
              <Brand small />
            </main>
            <footer className="setup-footer is-progress">
              <ProgressBar progress={progress} />
              <div className="setup-progress-row">
                <p className="setup-status" role="status">
                  <ProgressText progress={progress} />
                </p>
                <button
                  type="button"
                  className="setup-secondary"
                  onClick={() => setConfirmOpen(true)}
                  disabled={!canCancel}
                  title={!canCancel ? '설치를 마무리하는 중이라 지금은 취소할 수 없어요' : undefined}
                >
                  취소
                </button>
              </div>
            </footer>
          </>
        )}

        {screen.name === 'done' && (
          <>
            <main className="setup-body" data-tauri-drag-region>
              <Check />
              <h1 className="setup-heading">설치를 마쳤어요</h1>
              <p className="setup-hint is-center">이제 MyLauncher를 켜서 로그인하면 바로 플레이할 수 있어요</p>
            </main>
            <footer className="setup-footer">
              <button type="button" className="setup-ghost" onClick={closeWindow}>
                닫기
              </button>
              <button type="button" className="setup-primary" onClick={launchAndClose} autoFocus>
                MyLauncher 실행
              </button>
            </footer>
          </>
        )}

        {screen.name === 'installed' && (
          <>
            <main className="setup-body" data-tauri-drag-region>
              <Brand small />
              <h1 className="setup-heading">MyLauncher가 이미 설치돼 있어요</h1>
              <p className="setup-hint is-center">설치된 버전 {screen.version}</p>
            </main>
            <footer className="setup-footer">
              <button type="button" className="setup-secondary" onClick={() => setScreen({ name: 'options' })}>
                다시 설치
              </button>
              <button type="button" className="setup-primary" onClick={launchAndClose} autoFocus>
                실행
              </button>
            </footer>
          </>
        )}

        {screen.name === 'error' && (
          <>
            <main className="setup-body" data-tauri-drag-region>
              <h1 className="setup-heading">설치하지 못했어요</h1>
              <p className="setup-error" role="alert">
                {screen.message}
              </p>
            </main>
            <footer className="setup-footer">
              <button type="button" className="setup-ghost" onClick={closeWindow}>
                닫기
              </button>
              <button type="button" className="setup-primary" onClick={startInstall} autoFocus>
                다시 시도
              </button>
            </footer>
          </>
        )}
      </div>

      {/* 받기가 끝나 취소할 수 없게 되면 확인 창도 저절로 사라진다 */}
      {confirmOpen && canCancel && <ConfirmQuit onKeep={() => setConfirmOpen(false)} onQuit={quitInstall} />}
    </div>
  );
}

function Brand({ small = false }: { small?: boolean }) {
  return (
    <div className={small ? 'setup-brand is-small' : 'setup-brand'}>
      <svg className="setup-logo" viewBox="0 0 48 48" width={small ? 48 : 72} height={small ? 48 : 72} aria-hidden="true">
        <path d="M24 5 43 24 24 43 5 24Z" fill="none" stroke="currentColor" strokeWidth="3" strokeLinejoin="round" />
        <path d="M24 15 33 24 24 33 15 24Z" fill="currentColor" />
      </svg>
      {!small && <span className="setup-name">MyLauncher</span>}
    </div>
  );
}

function Check() {
  return (
    <svg className="setup-check-icon" viewBox="0 0 48 48" width="56" height="56" aria-hidden="true">
      <circle cx="24" cy="24" r="21" fill="none" stroke="currentColor" strokeWidth="2.5" />
      <path d="M15 24.5l6 6 12-13" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function ProgressBar({ progress }: { progress: Progress | null }) {
  const known = progress?.phase === 'download' && progress.total ? (progress.received ?? 0) / progress.total : null;
  return (
    <div
      className={known === null ? 'setup-bar' : 'setup-bar is-determinate'}
      role="progressbar"
      aria-label="설치 진행률"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={known === null ? undefined : Math.round(known * 100)}
    >
      <div className="setup-bar-fill" style={known === null ? undefined : { transform: `scaleX(${known})` }} />
    </div>
  );
}

function ProgressText({ progress }: { progress: Progress | null }) {
  if (!progress) return <>준비하는 중…</>;
  if (progress.phase === 'download') {
    if (progress.total) return <>설치 파일 받는 중… {mb(progress.received ?? 0)} / {mb(progress.total)} MB</>;
    return <>최신 버전 확인 중…</>;
  }
  if (progress.phase === 'verify') return <>파일이 안전한지 확인하는 중…</>;
  return <>설치하는 중…</>;
}

function ConfirmQuit({ onKeep, onQuit }: { onKeep: () => void; onQuit: () => void }) {
  const keepRef = useRef<HTMLButtonElement>(null);
  // 받는 동안 화면이 계속 다시 그려지므로, 처음 열릴 때 한 번만 "계속 설치"에 초점을 둔다
  const onKeepRef = useRef(onKeep);
  onKeepRef.current = onKeep;
  useEffect(() => {
    keepRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onKeepRef.current();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);
  return (
    <div className="setup-overlay">
      <div className="setup-dialog" role="alertdialog" aria-modal="true" aria-labelledby="quit-title" aria-describedby="quit-desc">
        <h2 id="quit-title">설치를 취소하고 종료할까요?</h2>
        <p id="quit-desc">지금 그만두면 MyLauncher가 설치되지 않아요</p>
        <div className="setup-dialog-actions">
          <button type="button" className="setup-ghost" ref={keepRef} onClick={onKeep}>
            계속 설치
          </button>
          <button type="button" className="setup-danger" onClick={onQuit}>
            종료
          </button>
        </div>
      </div>
    </div>
  );
}
