// 설정 > 업데이트 > "버전 골라서 설치": GitHub 릴리스 목록을 보여 주고, 고른 버전을 받아 설치한다 (받기·서명 확인은 메인 프로세스가 한다).
// 확인 창(dialog)도 이 카드 안에 있다. 정보 탭의 "실행 환경" 줄(RuntimeVersions)도 여기서 같이 그린다.
import { useEffect, useRef, useState } from 'react';
import { compareVersions } from '../../lib/version';
import { getSettings, saveSettings } from '../../lib/settingsStore';
import { closeDialog } from '../../lib/ui';

interface Item {
  version: string;
  date: string;
  prerelease: boolean;
}
interface Pending {
  version: string;
  lower: boolean;
}

export function VersionInstallCard({ shown, currentVersion }: { shown: boolean; currentVersion: string }) {
  const [list, setList] = useState<Item[] | null>(null); // 불러온 목록
  const [status, setStatus] = useState('');
  const [isError, setIsError] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false); // 받는 중이면 다른 버튼을 막는다
  const [pending, setPending] = useState<Pending | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const busyRef = useRef(false);
  busyRef.current = busy;
  const listRef = useRef<Item[] | null>(null);
  listRef.current = list;

  const load = async () => {
    setStatus('목록을 불러오는 중…');
    setLoading(true);
    try {
      const result = await window.launcher.listLauncherVersions();
      if (!result.ok) throw new Error(result.error);
      setList(result.versions);
      setStatus(result.versions.length ? '' : '설치할 수 있는 버전이 없어요.');
      setIsError(false);
    } catch (error) {
      setList(null);
      // 서버에 아직 아무 버전도 없으면(404) 오류가 아니라 "아직 없음"이다. 상태 코드 숫자는 쉬운 말에서 뺀다 (로그에는 남는다)
      const message = String((error as Error).message || '').replace(/\s*\(\d{3}\)\s*$/, '');
      setStatus(/아직 올라오지 않았/.test(message) ? '아직 올라온 버전이 없어요. 나중에 [새로고침]을 눌러 보세요.' : `목록을 불러오지 못했어요. ${message} [새로고침]으로 다시 해 볼 수 있어요.`);
      setIsError(true);
    }
    setLoading(false);
  };

  // 업데이트 탭을 처음 열 때 한 번 자동으로 불러온다
  useEffect(() => {
    if (shown && !listRef.current && !busyRef.current) load();
  }, [shown]);

  // 받는 중 진행 상황
  useEffect(
    () =>
      window.launcher.onVersionProgress(({ version, phase, percent }) => {
        setStatus(phase === 'verify' ? `v${version} 서명 확인 중…` : `v${version} 받는 중… ${percent}%`);
      }),
    [],
  );

  // "설치" 버튼: 확인 창을 먼저 띄운다 (낮은 버전이면 주의 글을 붙인다)
  const ask = (version: string) => {
    setPending({ version, lower: compareVersions(version, currentVersion) < 0 });
    dialog.current?.showModal();
  };

  const install = async () => {
    if (!pending) return;
    const { version, lower } = pending;
    await closeDialog(dialog.current!);
    setBusy(true);
    setStatus(`v${version} 받는 중… 0%`);
    setIsError(false);
    const previousAutoCheck = getSettings() ? getSettings()!.autoCheckUpdate : true;
    // 낮은 버전으로 내릴 때는 설치 전에 자동 업데이트를 끈다 (설치하면 런처가 바로 꺼지므로 먼저 저장한다)
    if (lower && previousAutoCheck) await saveSettings({ autoCheckUpdate: false });
    const result = await window.launcher.installLauncherVersion(version).catch((error) => ({ ok: false, error: String(error.message || error) }));
    if (result.ok) {
      setStatus(`v${version}을 설치하러 런처를 닫아요…`);
      return; // 곧 런처가 꺼지고 설치 프로그램이 이어 간다
    }
    if (lower && previousAutoCheck) await saveSettings({ autoCheckUpdate: true }); // 설치하지 못했으니 되돌린다
    setBusy(false);
    setStatus(`설치하지 못했어요. ${result.error || ''}`.trim());
  };

  return (
    <div className="card">
      <div className="row">
        <div className="row-text">
          <h2>버전 골라서 설치</h2>
          <p className="versions">{'원하는 버전을 직접 받아 설치해요. "테스트"는 아직 충분히 시험되지 않은 버전이에요. 지금보다 낮은 버전을 설치하면 자동 업데이트가 꺼져요.'}</p>
        </div>
        <button className="outline-button" id="versions-load" type="button" disabled={loading || busy} onClick={load}>새로고침</button>
      </div>
      <p className={`versions${isError ? ' error' : ''}`} id="versions-status" aria-live="polite">{status}</p>
      <div className="version-list" id="version-list">
        {(list ?? []).map((item) => {
          const isCurrent = item.version === currentVersion;
          return (
            <div className="version-row" key={item.version}>
              <strong>{`v${item.version}`}</strong>
              <span className={`chip ${item.prerelease ? 'warn' : 'accent'}`}>{item.prerelease ? '테스트' : '릴리즈'}</span>
              <span className="versions version-date">{item.date}</span>
              <button type="button" className="outline-button version-install" data-version={item.version} disabled={isCurrent || busy} onClick={() => ask(item.version)}>
                {isCurrent ? '설치됨' : '설치'}
              </button>
            </div>
          );
        })}
      </div>
      <dialog ref={dialog} id="version-dialog" className="notice-dialog logout-dialog" aria-labelledby="version-dialog-title">
        <div className="notice-dialog-body">
          <h2 id="version-dialog-title">{pending ? `v${pending.version}을 설치할까요?` : ''}</h2>
          <p className="versions" id="version-dialog-desc">설치 파일을 받아서 서명을 확인한 뒤 설치하고, 런처가 다시 켜져요. 게임을 하는 중에는 설치할 수 없어요.</p>
          <p className="versions" id="version-dialog-warn" hidden={!pending?.lower}>
            지금보다 낮은 버전이에요. 설정이나 모드 파일이 맞지 않을 수 있어요. 자동 업데이트는 꺼 둘게요 (설정 → 업데이트에서 다시 켤 수 있어요).
          </p>
          <div className="logout-foot">
            <button className="secondary-button" id="version-dialog-cancel" type="button" onClick={() => closeDialog(dialog.current!)}>취소</button>
            <button id="version-dialog-ok" type="button" onClick={install}>설치</button>
          </div>
        </div>
      </dialog>
    </div>
  );
}

// 정보 탭의 "실행 환경" 값
export function RuntimeVersions() {
  const v = window.launcher.versions;
  return (
    <>
      <dt>실행 환경</dt>
      <dd id="versions">{`Tauri ${v.tauri} · WebView2 ${v.webview} · Rust`}</dd>
    </>
  );
}
