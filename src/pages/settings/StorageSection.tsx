// 전체 설정 › 저장 공간: 게임 폴더(용량·옮기기) · 같은 파일 합치기 · 타임머신 · 로그 정리 · 캐시 · 런처 데이터 폴더 · 다른 런처에서 가져오기
import { useCallback, useEffect, useRef, useState } from 'react';
import { Switch } from '../../components/Switch';
import { formatBytes } from '../../lib/format';
import { openImportLocal } from '../../lib/play/playFlow';
import { saveSettings, type SettingsData } from '../../lib/settings/settingsStore';
import { inTauri, invoke } from '../../lib/tauri';
import { closeDialog } from '../../lib/ui';
import { Fold, I, Row, ScopeTag, Sec, onOff, type ActiveInst } from './sheet';

// 게임 폴더 위치. 위치를 바꾸면 'mylauncher:library-changed'로 알린다.
export function useLibraryInfo(trigger: number) {
  const [info, setInfo] = useState<{ root: string; missing: boolean } | null>(null);
  const load = useCallback(async () => {
    try {
      setInfo(await window.launcher.getLibraryInfo());
    } catch {
      setInfo(null);
    }
  }, []);
  useEffect(() => {
    load();
  }, [trigger, load]);
  useEffect(() => {
    window.addEventListener('mylauncher:library-changed', load);
    return () => window.removeEventListener('mylauncher:library-changed', load);
  }, [load]);
  return info;
}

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

const NEEDS = '게임 폴더를 찾을 수 없어요';

// 같은 파일 합치기 (Rust game/setup/dedup.rs dedup_scan·dedup_run)
interface DedupScan {
  ok: boolean;
  error?: string;
  groups?: number;
  files?: number;
  bytes?: number;
  shared?: number;
}
interface DedupRun {
  ok: boolean;
  error?: string;
  linked?: number;
  saved?: number;
  skipped?: string[];
  skippedCount?: number;
  cleaned?: number;
}

export default function StorageSection({ data, library, inst, visible }: { data: SettingsData | null; library: { root: string; missing: boolean } | null; inst: ActiveInst | null; visible: boolean }) {
  const missing = Boolean(library?.missing);

  // ---- 용량 (묶음이 화면에 보일 때 한 번 계산한다. 폴더를 다 훑어서 느릴 수 있다) ----
  const [usage, setUsage] = useState<Usage | null>(null);
  const [usageState, setUsageState] = useState<'idle' | 'busy' | 'fail'>('idle');
  const usageBusy = useRef(false);
  const refreshUsage = useCallback(async () => {
    if (usageBusy.current) return;
    usageBusy.current = true;
    setUsageState('busy');
    try {
      const result = await window.launcher.getLibraryUsage();
      if (!result.ok) throw new Error(result.error);
      setUsage(result.usage as Usage);
      setUsageState('idle');
    } catch {
      setUsageState('fail');
    } finally {
      usageBusy.current = false;
    }
  }, []);

  // ---- 캐시·임시 파일 ----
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

  // ---- 같은 파일 합치기 (여러 인스턴스에 똑같은 모드가 있으면 한 벌만 저장) ----
  const [dedup, setDedup] = useState<DedupScan | null>(null);
  const [dedupNote, setDedupNote] = useState('');
  const [dedupBusy, setDedupBusy] = useState(false);
  const refreshDedup = useCallback(async () => {
    if (!inTauri) return;
    setDedup(await invoke<DedupScan>('dedup_scan').catch(() => null));
  }, []);
  const runDedup = async () => {
    setDedupBusy(true);
    setDedupNote('');
    try {
      const r = await invoke<DedupRun>('dedup_run');
      if (!r.ok) setDedupNote(r.error ?? '정리하지 못했어요');
      else {
        const skipped = r.skippedCount ? ` · ${r.skippedCount}개는 건너뜀 (${r.skipped?.[0] ?? ''})` : '';
        setDedupNote(r.linked ? `${formatBytes(r.saved ?? 0)} 아꼈어요${skipped}` : `합칠 파일이 없었어요${skipped}`);
      }
      await Promise.all([refreshDedup(), refreshUsage()]);
    } catch {
      setDedupNote('정리하지 못했어요');
    } finally {
      setDedupBusy(false);
    }
  };

  // ---- 타임머신 기록 (Rust game/safety/timemachine.rs tm_usage·tm_clear_all) ----
  const [tm, setTm] = useState<{ ok: boolean; bytes: number; records: number } | null>(null);
  const [tmNote, setTmNote] = useState('');
  const [tmBusy, setTmBusy] = useState(false);
  const refreshTm = useCallback(async () => {
    if (!inTauri) return;
    setTm(await invoke<{ ok: boolean; bytes: number; records: number }>('tm_usage').catch(() => null));
  }, []);
  const clearTm = async () => {
    setTmBusy(true);
    try {
      const r = await invoke<{ ok: boolean; error?: string; cleaned?: number }>('tm_clear_all');
      setTmNote(r.ok ? '되돌리기 기록을 모두 휴지통으로 보냈어요' : (r.error ?? '지우지 못했어요'));
      await refreshTm();
    } catch {
      setTmNote('지우지 못했어요');
    } finally {
      setTmBusy(false);
    }
  };

  useEffect(() => {
    if (!visible) return;
    if (!missing) {
      refreshUsage();
      refreshDedup();
      refreshTm();
    }
    refreshCache();
  }, [visible, missing, refreshUsage, refreshCache, refreshDedup, refreshTm]);

  // ---- 로그·충돌 보고서 정리 (고른 인스턴스) ----
  const [cleanNote, setCleanNote] = useState('');
  const [cleanBusy, setCleanBusy] = useState(false);
  const logBytes = usage?.items.find((i) => i.key === 'logs')?.bytes ?? 0;
  const clean = async () => {
    setCleanBusy(true);
    try {
      const result = await window.launcher.cleanLibraryLogs();
      setCleanNote(result.ok ? `${result.count}개를 지워서 ${formatBytes(result.freed)}를 비웠어요` : result.error);
      if (result.ok) await refreshUsage();
    } catch {
      setCleanNote('정리하지 못했어요');
    } finally {
      setCleanBusy(false);
    }
  };

  const cacheTotal = cache ? cache.cacheBytes + cache.partBytes : 0;
  const clearCache = async () => {
    setCacheBusy(true);
    setCacheNote('');
    try {
      const r = await window.launcher.clearCache();
      setCacheNote(r.ok ? `${r.count}개를 휴지통으로 보내서 ${formatBytes(r.freed)}를 비웠어요` : r.error);
      await refreshCache();
    } catch {
      setCacheNote('지우지 못했어요');
    } finally {
      setCacheBusy(false);
    }
  };

  // ---- 게임 폴더 위치 바꾸기: 폴더를 고르면 메인이 검사하고, 통과하면 확인 창을 띄운다 ----
  const dialog = useRef<HTMLDialogElement>(null);
  const [message, setMessage] = useState('');
  const [dialogText, setDialogText] = useState('');
  const [dialogError, setDialogError] = useState('');
  const [progress, setProgress] = useState<number | null>(null);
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
      setMessage(result.leftover > 0 ? '새 위치로 바꿨어요. 옛 폴더 일부는 지우지 못했어요. 직접 지워 주세요' : '게임 폴더를 옮겼어요');
    } else {
      setDialogError(`${result.error} (원래 폴더는 그대로예요.)`); // 실패하거나 취소해도 원본은 그대로다
      setProgress(null);
      setCancelLabel('닫기');
    }
    window.dispatchEvent(new Event('mylauncher:library-changed'));
  };
  const cancel = () => {
    if (moving) window.launcher.cancelLibraryMove();
    else closeDialog(dialog.current!);
  };

  const instTotal = (usage?.instances ?? []).reduce((a, i) => a + i.bytes, 0);
  const topInst = (usage?.instances ?? []).filter((i) => i.bytes > 0).sort((a, b) => b.bytes - a.bytes);
  const activeDetail = (usage?.items ?? []).filter((i) => i.bytes > 0 && i.key !== 'game' && i.key !== 'java');
  const activeBytes = activeDetail.reduce((a, i) => a + i.bytes, 0);
  const sizeText = missing ? '찾을 수 없음 · 마지막으로 쓴 위치' : usageState === 'busy' && !usage ? '게임 파일·모드·월드·런처 전용 Java · 용량을 계산하는 중…' : usageState === 'fail' ? '게임 파일·모드·월드·런처 전용 Java · 용량을 계산하지 못했어요' : usage ? `게임 파일·모드·월드·런처 전용 Java · 전체 ${formatBytes(usage.total)}` : '게임 파일·모드·월드·런처 전용 Java';
  const needs = { disabled: missing, title: missing ? NEEDS : undefined };

  return (
    <Sec id="s-storage" title="저장 공간" desc="게임 파일과 런처 데이터가 있는 곳이에요">
      <div className="sp-card">
        {missing && (
          <div className="sp-warn">
            <I g={''} />
            <span>
              <b>게임 폴더를 찾을 수 없어요</b>
              <span className="sp-m">다른 드라이브를 뺐다면 다시 연결하거나, [위치 바꾸기]로 새 폴더를 골라 주세요. 그때까지 로그 정리·가져오기·백업 복원은 쓸 수 없어요</span>
            </span>
          </div>
        )}
        <Row
          k="경로 용량 드라이브 폴더 위치"
          title="게임 폴더"
          desc={sizeText}
          after={
            <>
              <span className="sp-path" title={library?.root ?? ''}>
                {library?.root ?? ''}
              </span>
              {message && <span className="sp-m sp-done">{message}</span>}
            </>
          }
        >
          <span className="sp-acts">
            <button type="button" className="sp-b" disabled={missing} onClick={() => window.launcher.openGameFolder()}>
              폴더 열기
            </button>
            <button type="button" className={`sp-b${missing ? ' strong' : ''}`} onClick={change}>
              위치 바꾸기…
            </button>
          </span>
        </Row>
        {!missing && usage && (
          <Fold title="용량 자세히" sum={`공용 ${formatBytes(usage.shared)} · 인스턴스 ${formatBytes(instTotal)}`} k="용량 크기 공간">
            <Row title="공용 게임 파일·Java" desc="모든 인스턴스가 같이 써요">
              <span className="sp-val">{formatBytes(usage.shared)}</span>
            </Row>
            <Row title="인스턴스 전체" desc={topInst.slice(0, 4).map((i) => `${i.name} ${formatBytes(i.bytes)}`).join(' · ') || undefined}>
              <span className="sp-val">{formatBytes(instTotal)}</span>
            </Row>
            {inst && (
              <Row tags={<ScopeTag inst={inst} />} desc={activeDetail.map((i) => `${i.label} ${formatBytes(i.bytes)}`).join(' · ') || '비어 있어요'}>
                <span className="sp-val">{formatBytes(activeBytes)}</span>
              </Row>
            )}
          </Fold>
        )}
        <Row
          k="같은 파일 합치기 중복 하드 링크 용량 아끼기 모드"
          title="같은 파일 합치기"
          desc={
            dedupNote ||
            (!dedup
              ? '인스턴스 여러 개에 똑같은 모드가 있으면 한 벌만 저장해요 · 찾는 중…'
              : !dedup.ok
                ? (dedup.error ?? '찾지 못했어요')
                : `${dedup.bytes ? `${formatBytes(dedup.bytes)} 아낄 수 있어요 (파일 ${dedup.files}개)` : '더 합칠 파일이 없어요'}${dedup.shared ? ` · 지금 ${formatBytes(dedup.shared)} 아끼는 중` : ''} · 인스턴스 폴더 모양은 그대로예요`)
          }
        >
          <button type="button" className="sp-b" {...needs} disabled={missing || dedupBusy || !dedup?.bytes} onClick={runDedup}>
            {dedupBusy ? '정리하는 중…' : '정리하기'}
          </button>
        </Row>
        <Row k="같은 파일 합치기 새로 받는 모드 하드 링크" title="새로 받는 모드도 합치기" desc="이미 저장해 둔 것과 같은 파일이면 받지 않고 합쳐요">
          <Switch id="set-dedup-new" label="새로 받는 모드도 합치기" checked={data?.settings.dedupNew ?? true} onChange={(v) => saveSettings({ dedupNew: v }, { label: `새로 받는 모드도 합치기: ${onOff(v)}` })} />
        </Row>
        <Row k="되돌리기 타임머신 기록 스냅샷 백업 모드" title="되돌리기 자동 기록" desc="모드·팩·버전을 바꾸기 전 상태를 기록해요. 인스턴스 ⋯ 메뉴 › 되돌리기에서 되돌려요 (월드는 담지 않아요)">
          <Switch id="set-time-machine" label="되돌리기 자동 기록" checked={data?.settings.timeMachine ?? true} onChange={(v) => saveSettings({ timeMachine: v }, { label: `되돌리기 자동 기록: ${onOff(v)}` })} />
        </Row>
        <Row
          k="되돌리기 타임머신 기록 지우기 용량 스냅샷"
          title="되돌리기 기록이 쓰는 공간"
          desc={tmNote || (!tm ? '계산하는 중…' : `기록 ${tm.records}개 · ${formatBytes(tm.bytes)} (인스턴스와 같은 파일은 공간을 쓰지 않아요) · 인스턴스마다 최근 20개 + 2주 동안 하루 하나만 남겨요`)}
        >
          <button type="button" className="sp-b" {...needs} disabled={missing || tmBusy || !tm?.records} onClick={clearTm}>
            {tmBusy ? '지우는 중…' : '모두 지우기'}
          </button>
        </Row>
        <Row
          k="로그 크래시 충돌 정리 삭제 용량"
          title="로그·충돌 보고서 정리"
          tags={<ScopeTag inst={inst} />}
          desc={cleanNote || (usage && !logBytes ? '지울 로그가 없어요' : `오래된 로그와 충돌 보고서를 휴지통으로 보내요${logBytes ? ` · ${formatBytes(logBytes)}` : ''}`)}
        >
          <button type="button" className="sp-b" {...needs} disabled={missing || !inst || cleanBusy || (usage !== null && !logBytes)} onClick={clean}>
            정리
          </button>
        </Row>
        <Row
          k="캐시 임시 정리 삭제 용량"
          title="캐시·임시 파일"
          desc={cacheNote || (cache ? `모드 정보 ${formatBytes(cache.cacheBytes)} · 받다 만 파일 ${formatBytes(cache.partBytes)} · 지우면 휴지통으로 가고, 필요할 때 다시 만들어요` : '크기를 계산하는 중…')}
        >
          <button type="button" className="sp-b" disabled={cacheBusy || cacheTotal === 0} onClick={clearCache}>
            지우기
          </button>
        </Row>
        <Row
          k="설정 파일 경로 폴더"
          title="런처 데이터 폴더"
          desc="설정과 로그인 정보"
          after={
            <span className="sp-path" title={data?.info.dataFolder ?? ''}>
              {data?.info.dataFolder ?? ''}
            </span>
          }
        >
          <button type="button" className="sp-b" onClick={() => window.launcher.openDataFolder()}>
            폴더 열기
          </button>
        </Row>
        <Row k="curseforge modrinth 프리즘 prism 가져오기 옮기기" title="다른 런처에서 가져오기" desc="CurseForge 앱·Modrinth 앱·프리즘 런처의 인스턴스를 복사해 와요. 원래 파일은 그대로예요">
          <button type="button" className="sp-b" {...needs} onClick={() => openImportLocal()}>
            찾아보기…
          </button>
        </Row>
      </div>

      {/* 게임 폴더 옮기기 확인 창 */}
      <dialog ref={dialog} id="library-dialog" className="notice-dialog logout-dialog" aria-labelledby="library-title">
        <div className="notice-dialog-body">
          <h2 id="library-title">게임 폴더를 옮길까요?</h2>
          <p className="versions" style={{ whiteSpace: 'pre-line' }}>
            {dialogText}
          </p>
          <div className="progress" hidden={progress === null}>
            <span style={{ transform: `scaleX(${progress ?? 0})` }}></span>
          </div>
          <p className="versions" hidden={!dialogError}>
            {dialogError}
          </p>
          <div className="logout-foot">
            <button className="secondary-button" type="button" onClick={cancel}>
              {cancelLabel}
            </button>
            <button type="button" disabled={moving} onClick={move}>
              옮기기
            </button>
          </div>
        </div>
      </dialog>
    </Sec>
  );
}
