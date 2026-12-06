import { useCallback, useEffect, useRef, useState } from 'react';
import { formatBytes } from '../../lib/format';
import type { SettingsData } from '../../lib/settingsStore';
import { closeDialog } from '../../lib/ui';
import { openImportLocal } from '../../lib/playFlow';
import { useLibraryInfo } from './RunPanel';

interface UsageItem {
  key: string;
  label: string;
  bytes: number;
}
interface Usage {
  total: number;
  items: UsageItem[];
  instances?: { name: string; bytes: number }[];
  shared: number;
  activeName?: string;
}

export default function FoldersPanel({ data, loadSeq, shown, hidden }: { data: SettingsData | null; loadSeq: number; shown: boolean; hidden: boolean }) {
  const library = useLibraryInfo(loadSeq);

  // ---- 게임 폴더 용량 보기와 로그·충돌 보고서 정리. 월드·모드·백업은 건드리지 않는다 ----
  const [usageText, setUsageText] = useState<string | null>(null);
  const [canClean, setCanClean] = useState(false);
  const [cleanBusy, setCleanBusy] = useState(false);
  const usageBusy = useRef(false);
  const refreshUsage = useCallback(async () => {
    if (usageBusy.current) return;
    usageBusy.current = true;
    setUsageText('용량을 계산하는 중…');
    try {
      const result = await window.launcher.getLibraryUsage();
      if (!result.ok) throw new Error(result.error);
      const { total, items, instances, shared, activeName } = result.usage as Usage;
      // 첫 줄: 전체와 인스턴스별, 둘째 줄: 고른 인스턴스의 세부
      const perInstance = (instances || []).filter((i) => i.bytes > 0).sort((a, b) => b.bytes - a.bytes).map((i) => `${i.name} ${formatBytes(i.bytes)}`);
      const first = [`전체 ${formatBytes(total)}`, ...perInstance, shared > 0 ? `공용 게임 파일·Java ${formatBytes(shared)}` : ''].filter(Boolean).join(' · ');
      const detail = items.filter((i) => i.bytes > 0 && i.key !== 'game' && i.key !== 'java').map((i) => `${i.label} ${formatBytes(i.bytes)}`).join(' · ');
      setUsageText(detail ? `${first}\n고른 인스턴스(${activeName || ''}): ${detail}` : first);
      setCanClean((items.find((i) => i.key === 'logs')?.bytes ?? 0) > 0);
    } catch {
      setUsageText('용량을 계산하지 못했어요.');
    } finally {
      usageBusy.current = false;
    }
  }, []);
  // 저장 위치 탭을 열 때마다 게임 폴더 용량을 자동으로 보여 준다
  useEffect(() => {
    if (shown) refreshUsage();
  }, [shown, refreshUsage]);

  const clean = async () => {
    setCleanBusy(true);
    try {
      const result = await window.launcher.cleanLibraryLogs();
      if (result.ok) {
        await refreshUsage(); // 줄어든 용량을 바로 다시 보여 준다
        setUsageText((t) => `${t ?? ''} (로그·충돌 보고서 ${result.count}개를 지워서 ${formatBytes(result.freed)}를 비웠어요.)`);
        setCanClean(false);
      } else setUsageText(result.error);
    } catch {
      setUsageText('정리하지 못했어요.');
    } finally {
      setCleanBusy(false);
    }
  };

  // ---- 캐시·임시 파일: 모드 정보 기억과 받다 만 파일. 지워도 다시 만들어지고, 휴지통으로 가요 ----
  const [cache, setCache] = useState<{ cacheBytes: number; partBytes: number; partCount: number } | null>(null);
  const [cacheNote, setCacheNote] = useState('');
  const [cacheBusy, setCacheBusy] = useState(false);
  const refreshCache = useCallback(async () => {
    try {
      const r = await window.launcher.getCacheInfo();
      setCache(r.ok ? r : null);
    } catch {
      setCache(null);
    }
  }, []);
  useEffect(() => {
    if (shown) refreshCache();
  }, [shown, refreshCache]);
  const cacheTotal = cache ? cache.cacheBytes + cache.partBytes : 0;
  const clearCache = async () => {
    setCacheBusy(true);
    setCacheNote('');
    try {
      const r = await window.launcher.clearCache();
      setCacheNote(r.ok ? `${r.count}개를 휴지통으로 보내서 ${formatBytes(r.freed)}를 비웠어요.` : r.error);
      await refreshCache();
    } catch {
      setCacheNote('지우지 못했어요.');
    } finally {
      setCacheBusy(false);
    }
  };

  // ---- 게임 폴더 위치 바꾸기 ----
  // 폴더를 고르면 메인이 검사하고, 통과하면 확인 창을 띄운다. 경로는 메인이 기억해서 "옮기기"에서 쓴다.
  const dialog = useRef<HTMLDialogElement>(null);
  const [message, setMessage] = useState('');
  const [dialogText, setDialogText] = useState('');
  const [dialogError, setDialogError] = useState('');
  const [progress, setProgress] = useState<number | null>(null); // null = 진행 줄 숨김
  const [moving, setMoving] = useState(false);
  const [cancelLabel, setCancelLabel] = useState('취소');

  const change = async () => {
    setMessage('');
    const picked = await window.launcher.pickLibraryFolder();
    if (picked.canceled) return;
    if (!picked.ok) return setMessage(picked.error);
    setDialogText(picked.bytes > 0 ? `게임 파일 약 ${formatBytes(picked.bytes)}를 아래 폴더로 옮겨요. 옮기는 동안에는 게임을 켤 수 없어요.\n${picked.root}` : `게임 폴더 위치를 아래로 바꿔요.\n${picked.root}`);
    setDialogError('');
    setProgress(null);
    setMoving(false);
    setCancelLabel('취소');
    dialog.current?.showModal();
  };

  useEffect(
    () =>
      window.launcher.onLibraryProgress(({ done, total }: { done: number; total: number }) => {
        setProgress(total > 0 ? done / total : 0);
      }),
    [],
  );

  const move = async () => {
    setMoving(true);
    setCancelLabel('옮기기 취소');
    setDialogError('');
    setProgress(0);
    const result = await window.launcher.moveLibrary();
    setMoving(false);
    if (result.ok) {
      await closeDialog(dialog.current!);
      setMessage(result.leftover > 0 ? '새 위치로 바꿨어요. 옛 폴더 일부는 지우지 못했어요. 직접 지워 주세요.' : '게임 폴더를 옮겼어요.');
    } else {
      // 실패하거나 취소해도 원본은 그대로다.
      setDialogError(`${result.error} (원래 폴더는 그대로예요.)`);
      setProgress(null);
      setCancelLabel('닫기');
    }
    window.dispatchEvent(new Event('mylauncher:library-changed'));
  };

  // 옮기는 중에는 "취소"가 옮기기를 멈추고, 아닐 때는 창만 닫는다.
  const cancel = () => {
    if (moving) window.launcher.cancelLibraryMove();
    else closeDialog(dialog.current!);
  };

  return (
    <div className="settings-panel" data-tab-panel="folders" hidden={hidden}>
      <h2 className="tab-title">저장 위치</h2>
      <p className="versions">게임 파일과 런처 데이터가 저장되는 폴더예요</p>
      <div className="card">
        <h2>게임 폴더</h2>
        <div className="row">
          <input className="text-input" id="set-library-folder" type="text" readOnly aria-label="게임 폴더 위치" value={library?.root ?? ''} title={library?.root ?? ''} />
          <button className="secondary-button" id="open-library-folder" type="button" onClick={() => window.launcher.openGameFolder()}>폴더 열기</button>
          <button className="secondary-button" id="change-library-folder" type="button" onClick={change}>위치 바꾸기</button>
        </div>
        <p className="versions">게임 파일, 모드, 월드 세이브, 런처 전용 Java가 이 폴더에 저장돼요.</p>
        <p className="versions" id="library-usage-text" hidden={usageText === null} style={{ whiteSpace: 'pre-line' }}>{usageText}</p>
        <div className="row">
          <button className="secondary-button" id="library-clean-btn" type="button" hidden={!canClean} disabled={cleanBusy} onClick={clean}>로그·충돌 보고서 정리</button>
        </div>
        <p className="versions library-missing" id="library-missing" hidden={!library?.missing}>이 폴더를 찾을 수 없어요. 다른 드라이브를 뺐다면 다시 연결하거나, 위치 바꾸기로 새 폴더를 골라 주세요.</p>
        <p className="versions" id="library-message" hidden={!message}>{message}</p>
      </div>
      <div className="card">
        <h2>캐시·임시 파일</h2>
        <div className="row">
          <div className="row-text">
            <p className="versions" id="cache-text">
              {cache ? `모드 정보 기억 ${formatBytes(cache.cacheBytes)} · 받다 만 파일 ${formatBytes(cache.partBytes)} (${cache.partCount}개)` : '크기를 계산하는 중…'}
            </p>
            <p className="versions">지워도 필요할 때 다시 만들어져요. 모드 목록의 그림·이름이 이상할 때 지우면 새로 읽어 와요. 게임 본체·월드·모드 파일은 건드리지 않고, 지운 파일은 휴지통으로 가요.</p>
          </div>
          <button className="secondary-button" id="cache-clear-btn" type="button" disabled={cacheBusy || cacheTotal === 0} onClick={clearCache}>지우기</button>
        </div>
        <p className="versions" id="cache-note" hidden={!cacheNote}>{cacheNote}</p>
      </div>
      <div className="card">
        <h2>다른 런처에서 가져오기</h2>
        <div className="row">
          <p className="versions">CurseForge 앱·Modrinth 앱·프리즘 런처에서 쓰던 인스턴스를 복사해서 가져와요. 원래 런처의 파일은 그대로 둬요.</p>
          <button className="secondary-button" id="import-local-open" type="button" onClick={() => openImportLocal()}>찾아보기</button>
        </div>
      </div>
      <div className="card">
        <h2>런처 데이터 폴더</h2>
        <div className="row">
          <input className="text-input" id="set-data-folder" type="text" readOnly aria-label="런처 데이터 폴더 위치" value={data?.info.dataFolder ?? ''} title={data?.info.dataFolder ?? ''} />
          <button className="secondary-button" id="open-data-folder" type="button" onClick={() => window.launcher.openDataFolder()}>폴더 열기</button>
        </div>
        <p className="versions">런처 설정과 로그인 정보가 이 폴더에 저장돼요.</p>
      </div>

      {/* 게임 폴더 옮기기 확인 창 */}
      <dialog ref={dialog} id="library-dialog" className="notice-dialog logout-dialog" aria-labelledby="library-title">
        <div className="notice-dialog-body">
          <h2 id="library-title">게임 폴더를 옮길까요?</h2>
          <p className="versions" id="library-dialog-text">{dialogText}</p>
          <div className="progress" id="library-progress" hidden={progress === null}>
            <span id="library-progress-fill" style={{ transform: `scaleX(${progress ?? 0})` }}></span>
          </div>
          <p className="versions" id="library-dialog-error" hidden={!dialogError}>{dialogError}</p>
          <div className="logout-foot">
            <button className="secondary-button" id="library-cancel" type="button" onClick={cancel}>{cancelLabel}</button>
            <button id="library-ok" type="button" disabled={moving} onClick={move}>옮기기</button>
          </div>
        </div>
      </dialog>
    </div>
  );
}
