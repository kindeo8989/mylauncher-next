// 처음 켤 때 설정 화면: 외관 → 게임 폴더 → 계정 → (다른 런처에서 쓰던 인스턴스를 찾았으면) 가져오기. 런처 화면 위를 덮고, 끝내면 사라진다.
// 처음 쓰는 사람은 세 단계, 예전 버전에서 업데이트한 사람은 외관만 본다 (Rust core/first_run.rs가 정한다). 가져오기 단계는 찾은 게 있을 때만 끝에 붙는다.
// 고르는 즉시 적용·저장되는 기능들(테마, 게임 폴더 옮기기, 로그인)을 그대로 불러 쓴다.
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { FaceBox } from '../components/FaceBox';
import StepProgress from '../components/StepProgress';
import { doLogin, getAccount, subscribeAccount } from '../lib/accountStore';
import { formatBytes } from '../lib/format';
import { inTauri, invoke } from '../lib/tauri';
import { PALETTES, THEMES } from './settings/LookPanel';
import ImportLocal, { importable, scanLocal } from '../components/ImportLocal';
import type { ImportCandidate } from './instances/types';

export type SetupMode = 'full' | 'look' | 'none';

const STEP_NAMES = { look: '외관', folder: '게임 폴더', account: '계정', import: '가져오기' } as const;
type Step = keyof typeof STEP_NAMES;

// Rust core/first_run.rs의 setup_status. Tauri 밖(브라우저 미리보기)에서는 보이지 않는다.
export async function loadSetupMode(): Promise<SetupMode> {
  if (!inTauri) return 'none';
  try {
    const r = await invoke<{ mode?: string }>('setup_status');
    return r.mode === 'full' || r.mode === 'look' ? r.mode : 'none';
  } catch {
    return 'none';
  }
}

export default function SetupWizard({ mode, onDone }: { mode: 'full' | 'look'; onDone: () => void }) {
  // 다른 런처에서 쓰던 인스턴스: 켜자마자 뒤에서 찾아 두고, 있으면 마지막 단계로 붙인다 (게임 폴더를 정한 뒤에 복사해야 해서 맨 뒤)
  const [found, setFound] = useState<ImportCandidate[] | null>(null);
  useEffect(() => {
    let stale = false;
    scanLocal().then((list) => !stale && setFound(list));
    return () => {
      stale = true;
    };
  }, []);
  const hasImport = found !== null && importable(found).length > 0;
  // 업데이트한 사람은 로그인이 안 되어 있을 때만 계정 단계를 더한다 (켤 때 한 번 확인해 두고, 중간에 로그인해도 단계 수는 그대로)
  const [needLogin, setNeedLogin] = useState<boolean | null>(mode === 'look' ? null : false);
  useEffect(() => {
    if (mode !== 'look') return;
    let stale = false;
    window.launcher
      .authStatus()
      .then((s) => !stale && setNeedLogin(!s.name))
      .catch(() => !stale && setNeedLogin(false));
    return () => {
      stale = true;
    };
  }, [mode]);
  const steps: Step[] = [
    ...(mode === 'full' ? (['look', 'folder', 'account'] as Step[]) : needLogin ? (['look', 'account'] as Step[]) : (['look'] as Step[])),
    ...(hasImport ? (['import'] as Step[]) : []),
  ];
  const [index, setIndex] = useState(0);
  const [busy, setBusy] = useState(false); // 폴더를 옮기거나 로그인하는 동안 이전·다음을 막는다
  const [closing, setClosing] = useState(false);
  // 이 화면이 떠 있는 동안만 <html>에 표시를 붙인다: 제목 줄 배경을 비워서 아래 설정 화면 배경이 맨 위까지 이어진다 (setup.css)
  useEffect(() => {
    document.documentElement.classList.add('setup-open');
    return () => document.documentElement.classList.remove('setup-open');
  }, []);
  // 키보드 포커스를 이 화면 안에 가둔다: 뒤쪽 런처 화면(#app)을 inert로 막아 Tab이 빠져나가거나 안 보이는 버튼이 눌리지 않게 한다.
  // 처음 열릴 때와 단계가 바뀔 때는 포커스를 이 화면으로 옮겨, 스크린 리더가 새 단계의 제목부터 읽게 한다.
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const app = document.getElementById('app');
    app?.setAttribute('inert', '');
    return () => app?.removeAttribute('inert');
  }, []);
  useEffect(() => {
    root.current?.focus({ preventScroll: true });
  }, [index]);
  const step = steps[index];
  const last = index === steps.length - 1;
  const { name } = useSyncExternalStore(subscribeAccount, getAccount);

  const finish = async () => {
    setBusy(true);
    try {
      await invoke('setup_finish');
    } catch {
      // 기록을 못 해도 화면은 닫는다 (다음에 켤 때 다시 보일 뿐이다)
    }
    setClosing(true);
    window.setTimeout(onDone, 200); // 사라지는 움직임이 끝난 뒤
  };

  const nextLabel = !last ? '다음' : step === 'import' ? '가져오지 않고 시작' : mode === 'look' && step === 'look' ? '확인' : '시작';

  return (
    <div ref={root} tabIndex={-1} className={`setup${closing ? ' closing' : ''}`} role="dialog" aria-modal="true" aria-labelledby="setup-title">
      {steps.length > 1 && (
        <div className="setup-top">
          <StepProgress names={steps.map((s) => STEP_NAMES[s])} current={index} />
        </div>
      )}

      <div className="setup-body">
        {step === 'look' && <LookStep upgraded={mode === 'look'} />}
        {step === 'folder' && <FolderStep setBusy={setBusy} />}
        {step === 'account' && <AccountStep setBusy={setBusy} />}
        {step === 'import' && found && <ImportStep found={found} onStarted={finish} />}
      </div>

      <div className="setup-foot">
        {index > 0 && (
          <button className="secondary-button" type="button" disabled={busy} onClick={() => setIndex(index - 1)}>
            이전
          </button>
        )}
        <span className="setup-foot-gap"></span>
        {/* 계정 단계에서는 로그인해야 다음으로 넘어간다 */}
        <button className={step === 'import' ? 'setup-skip' : undefined} type="button" disabled={busy || (step === 'account' && !name) || needLogin === null} onClick={() => (last ? finish() : setIndex(index + 1))}>
          {nextLabel}
        </button>
      </div>
    </div>
  );
}

// ---- 1. 외관: 밝기와 포인트 색. 고르면 theme.js가 바로 적용·저장한다 ----
function LookStep({ upgraded }: { upgraded: boolean }) {
  const [theme, setTheme] = useState(() => window.launcherTheme.get());
  const [palette, setPalette] = useState(() => window.launcherPalette.get());
  return (
    <section className="card setup-card">
      <h2 id="setup-title">{upgraded ? '새 런처의 모양을 골라 주세요' : '외관'}</h2>
      <p className="versions">{upgraded ? '런처가 새로워졌어요. 마음에 드는 밝기와 색을 고르세요. 나중에 설정 > 테마에서 바꿀 수 있어요.' : '밝기와 포인트 색을 골라요. 나중에 설정 > 테마에서 바꿀 수 있어요.'}</p>
      <h3 className="sub-title">밝기</h3>
      <div className="theme-tiles" role="radiogroup" aria-label="화면 테마">
        {THEMES.map((t) => (
          <label className="theme-tile" key={t.value}>
            <input
              type="radio"
              name="setup-theme"
              value={t.value}
              checked={theme === t.value}
              onChange={() => {
                window.launcherTheme.set(t.value);
                setTheme(t.value);
              }}
            />
            <span className="icon" aria-hidden="true">{t.icon}</span>
            <span className="tile-name">{t.name}</span>
          </label>
        ))}
      </div>
      <h3 className="sub-title palette-title">포인트 색</h3>
      <div className="theme-tiles palette-tiles" role="radiogroup" aria-label="포인트 색">
        {PALETTES.map((p) => (
          <label className="theme-tile palette-tile" key={p.value}>
            <input
              type="radio"
              name="setup-palette"
              value={p.value}
              checked={palette === p.value}
              onChange={() => {
                window.launcherPalette.set(p.value);
                setPalette(p.value);
              }}
            />
            <span className={`palette-swatch swatch-${p.value}`} aria-hidden="true"></span>
            <span className="tile-name">{p.name}</span>
          </label>
        ))}
      </div>
    </section>
  );
}

// ---- 2. 게임 폴더: 지금 위치와 남은 공간. 다른 폴더를 고르면 바로 옮긴다 (처음이라 옮길 파일이 거의 없다) ----
interface LibraryInfo {
  root: string;
  defaultRoot: string;
  isDefault: boolean;
  freeBytes: number;
  totalBytes: number;
}
type PickResult = { ok: true; root: string; bytes: number } | { ok: false; canceled?: boolean; error?: string };
type MoveResult = { ok: true; leftover: number } | { ok: false; error: string };

const LOW_SPACE_BYTES = 20 * 1024 ** 3; // 20GB

function FolderStep({ setBusy }: { setBusy: (b: boolean) => void }) {
  const [info, setInfo] = useState<LibraryInfo | null>(null);
  const [message, setMessage] = useState('');
  const [moving, setMoving] = useState(false);
  const [progress, setProgress] = useState(0);

  const refresh = useCallback(async () => {
    try {
      setInfo((await window.launcher.getLibraryInfo()) as LibraryInfo);
    } catch {
      setMessage('게임 폴더 정보를 읽지 못했어요.');
    }
  }, []);
  useEffect(() => {
    refresh();
  }, [refresh]);
  useEffect(() => window.launcher.onLibraryProgress(({ done, total }: { done: number; total: number }) => setProgress(total > 0 ? done / total : 0)), []);

  const change = async (toDefault: boolean) => {
    setMessage('');
    const picked = (await (toDefault ? window.launcher.pickDefaultLibraryFolder() : window.launcher.pickLibraryFolder())) as PickResult;
    if (!picked.ok) {
      if (!picked.canceled) setMessage(picked.error || '이 폴더는 쓸 수 없어요.');
      return;
    }
    setMoving(true);
    setBusy(true);
    setProgress(0);
    try {
      const result = (await window.launcher.moveLibrary()) as MoveResult;
      if (!result.ok) setMessage(`${result.error} (원래 폴더는 그대로예요.)`);
      else if (result.leftover > 0) setMessage('바꿨어요. 옛 폴더 일부는 지우지 못했어요.');
      window.dispatchEvent(new Event('mylauncher:library-changed'));
    } finally {
      setMoving(false);
      setBusy(false);
      refresh();
    }
  };

  const used = info && info.totalBytes > 0 ? (info.totalBytes - info.freeBytes) / info.totalBytes : 0;
  // 모드팩은 수십 GB가 될 수 있다: 남은 공간이 적으면 막대를 경고색으로 바꾸고 안내한다
  const low = info !== null && info.totalBytes > 0 && info.freeBytes < LOW_SPACE_BYTES;
  const drive = info?.root.slice(0, 2).toUpperCase() ?? '';

  return (
    <section className="card setup-card">
      <h2 id="setup-title">게임 폴더</h2>
      <p className="versions">게임 파일, 모드, 월드 세이브가 저장될 곳이에요. 모드팩을 여러 개 쓰면 수십 GB가 될 수 있으니 여유 있는 드라이브를 고르세요.</p>

      {/* 현재 경로와 바꾸는 버튼을 한 줄에: 눈에 띄는 버튼은 "고르기" 하나 */}
      <div className="setup-current">
        <div className="setup-current-text">
          <span className="setup-label">현재 경로</span>
          <span className="setup-path" title={info?.root}>{info?.root ?? '읽는 중…'}</span>
        </div>
        <div className="setup-row">
          <button className="secondary-button" type="button" disabled={moving || !info || info.isDefault} onClick={() => change(true)}>
            기본 경로
          </button>
          <button className="setup-small" type="button" disabled={moving} onClick={() => change(false)}>
            고르기
          </button>
        </div>
      </div>

      {/* 그 경로가 있는 드라이브: 얼마나 찼는지 한눈에 */}
      <span className="setup-label">저장될 드라이브</span>
      <div className={`setup-drive${low ? ' low' : ''}`}>
        <svg className="setup-drive-icon" viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
          <rect x="3" y="4" width="18" height="6" rx="2" fill="none" stroke="currentColor" strokeWidth="2" />
          <rect x="3" y="14" width="18" height="6" rx="2" fill="none" stroke="currentColor" strokeWidth="2" />
          <circle cx="7" cy="7" r="1" fill="currentColor" />
          <circle cx="7" cy="17" r="1" fill="currentColor" />
        </svg>
        <div className="setup-drive-main">
          <strong>{drive}</strong>
          <div className="setup-bar" aria-hidden="true">
            <span style={{ transform: `scaleX(${moving ? progress : used})` }}></span>
          </div>
          <div className="setup-drive-stats">
            <span>{moving ? '옮기는 중…' : info && info.totalBytes > 0 ? `사용 가능: ${formatBytes(info.freeBytes)}` : ''}</span>
            <span>{!moving && info && info.totalBytes > 0 ? `사용됨: ${formatBytes(info.totalBytes - info.freeBytes)}` : ''}</span>
          </div>
        </div>
      </div>
      {low && !moving && <p className="versions setup-message">남은 공간이 적어요. 모드팩은 수십 GB가 될 수 있으니 다른 드라이브를 고르는 걸 추천해요.</p>}
      {message && <p className="versions setup-message">{message}</p>}
    </section>
  );
}

// ---- 3. 계정: Microsoft 로그인. 건너뛰어도 되고, 나중에 홈이나 설정에서 로그인할 수 있다 ----
function AccountStep({ setBusy }: { setBusy: (b: boolean) => void }) {
  const { name, loginRunning } = useSyncExternalStore(subscribeAccount, getAccount);
  const [error, setError] = useState('');
  const login = async () => {
    setError('');
    setBusy(true);
    try {
      await doLogin();
    } catch {
      setError('로그인하지 못했어요. 다시 해 주세요.');
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="card setup-card">
      <h2 id="setup-title">계정</h2>
      <p className="versions">마인크래프트 자바 에디션을 산 Microsoft 계정으로 로그인해야 다음으로 넘어갈 수 있어요.</p>
      <div className="setup-account">
        <span className="setup-face">
          <FaceBox canvasId="setup-face-canvas" iconId="setup-face-icon" />
        </span>
        <div className="setup-account-text">
          <strong>{name ?? '로그인하지 않음'}</strong>
          <span className="versions">{name ? '로그인했어요' : '로그인하면 게임을 시작할 수 있어요'}</span>
        </div>
      </div>
      {!name && (
        <button className="setup-login" type="button" disabled={loginRunning} onClick={login}>
          <span className="icon" aria-hidden="true">{'\uE77B'}</span>
          {loginRunning ? '로그인 창이 열렸어요…' : 'Microsoft로 로그인'}
        </button>
      )}
      {error && <p className="versions setup-message">{error}</p>}
    </section>
  );
}

// ---- 4. 가져오기: 다른 런처에서 쓰던 인스턴스를 복사해 온다. [가져오기]는 복사를 뒤에서 시작하고 설정 화면을 끝낸다 ----
function ImportStep({ found, onStarted }: { found: ImportCandidate[]; onStarted: () => void }) {
  // 이 단계를 보여 줬으면 홈에서 다시 묻지 않는다
  useEffect(() => {
    invoke('import_mark_asked').catch(() => {});
  }, []);
  return (
    <section className="card setup-card">
      <h2 id="setup-title">다른 런처에서 쓰던 모드팩을 찾았어요</h2>
      <p className="versions">복사해서 가져와요. 원래 런처의 파일은 그대로 둬요. 가져오는 동안에도 런처를 쓸 수 있고, 진행은 위쪽 ↓ 버튼에 보여요.</p>
      <ImportLocal initial={found} onStarted={onStarted} />
    </section>
  );
}
