// 왼쪽 줄 아래의 ↻ 업데이트 확인: 누르면 RPG 서버 모드·모드팩·런처의 새 버전을 한 번에 확인하고, 받을 것을 한 창에 모아 보여 준다.
// 받을 게 있으면 빨간 점 (서버 모드 바뀜 · 런처 새 버전 준비됨 · 고른 인스턴스 모드팩 새 버전).
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { useApp } from '../app/AppContext';
import { inTauri, invoke } from '../lib/tauri';
import { getMods, loadModList, subscribeMods } from '../lib/modsStore';
import { getUpdateState, installBlockedReason, navDotVisible, subscribePlay } from '../lib/playStore';
import { openInstance, refreshServerDot } from '../lib/playFlow';
import { formatSize } from '../lib/format';
import type { Instance, ListResult, UpdateInfo } from '../pages/instances/types';
import { InstIcon } from '../pages/instances/parts';

interface Row {
  inst: Instance;
  info: UpdateInfo;
}

export default function UpdateCheck() {
  const loading = useSyncExternalStore(subscribeMods, getMods).loading;
  const dot = useSyncExternalStore(subscribePlay, navDotVisible);
  const launcher = useSyncExternalStore(subscribePlay, getUpdateState);
  const { showPage } = useApp();
  const [open, setOpen] = useState(false);
  const [checking, setChecking] = useState(false);
  const [rows, setRows] = useState<Row[] | null>(null);
  const [checkedAt, setCheckedAt] = useState(0);
  const button = useRef<HTMLButtonElement>(null);
  const box = useRef<HTMLDivElement>(null);

  const check = async () => {
    setOpen(true);
    if (checking) return;
    setChecking(true);
    window.launcher.checkUpdate().catch(() => {});
    loadModList(true);
    refreshServerDot();
    const found: Row[] = [];
    try {
      if (inTauri) {
        const list = await invoke<ListResult>('instances_list');
        const targets = (list.instances ?? []).filter((i) => i.managed || (i.source && i.source.provider !== 'file'));
        await Promise.all(
          targets.map(async (i) => {
            try {
              const info = await invoke<UpdateInfo>(i.managed ? 'server_update_check' : 'packs_check_update', i.managed ? { force: true } : { id: i.id });
              if (info.ok && info.hasUpdate) found.push({ inst: i, info });
            } catch {
              // 한 인스턴스를 못 확인해도 나머지는 보여 준다
            }
          }),
        );
      }
    } catch {
      // 목록을 못 읽으면 런처 확인 결과만 보여 준다
    }
    found.sort((a, b) => Number(Boolean(b.inst.managed)) - Number(Boolean(a.inst.managed)));
    setRows(found);
    setCheckedAt(Date.now());
    setChecking(false);
  };

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node) && !button.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false);
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);

  // RPG 서버 모드 받기: 그 인스턴스로 바꾸고 받기만 한다 (게임은 켜지 않는다)
  const getServerMods = async (i: Instance) => {
    setOpen(false);
    const err = await openInstance(i.id);
    if (!err) window.dispatchEvent(new Event('mylauncher:start-update'));
  };

  const blocked = installBlockedReason();
  const r = button.current?.getBoundingClientRect();
  const launcherLine =
    launcher.status === 'ready'
      ? `런처 ${launcher.version ?? ''} 준비됨 · 다시 시작하면 설치돼요`
      : launcher.status === 'downloading'
        ? `런처 ${launcher.version ?? ''} 받는 중${launcher.percent != null ? ` ${Math.round(launcher.percent)}%` : ''}`
        : launcher.status === 'checking'
          ? '런처 새 버전 확인 중…'
          : launcher.status === 'error'
            ? `런처 확인 실패${launcher.error ? `: ${launcher.error}` : ''}`
            : launcher.status === 'dev'
              ? '개발용 실행이라 런처 업데이트는 확인하지 않아요'
              : '런처는 최신이에요';

  return (
    <>
      <button ref={button} className="nav-item nav-bottom" id="nav-update" type="button" disabled={loading && !open} aria-haspopup="dialog" aria-expanded={open} onClick={() => (open ? setOpen(false) : check())} data-tip={open ? undefined : '업데이트 확인 (서버 모드·모드팩·런처)'} aria-label="업데이트 확인">
        <span className={`icon${checking ? ' spinning' : ''}`} aria-hidden="true">
          {''}
        </span>
        <span className="nav-dot" id="nav-update-dot" hidden={!dot}></span>
      </button>
      {open &&
        createPortal(
          <div ref={box} className="upd-pop" role="dialog" aria-label="업데이트" style={{ bottom: Math.max(8, window.innerHeight - (r?.bottom ?? 0)) }}>
            <div className="upd-head">
              <h2>업데이트</h2>
              <span className="versions">{checking ? '확인하는 중…' : checkedAt ? '방금 확인했어요' : ''}</span>
            </div>
            {rows?.map(({ inst, info }) => (
              <div key={inst.id} className="upd-row">
                <InstIcon icon={inst.icon} server={Boolean(inst.managed)} name={inst.name} />
                <div className="upd-text">
                  <strong>{inst.managed ? `${inst.name} · 서버 모드 ${info.serverCount ?? ''}개` : `${inst.name} · 모드팩 ${info.latest?.number ?? info.latest?.name ?? '새 버전'}`}</strong>
                  <span className="versions">{inst.managed ? (info.serverBytes ? `받을 크기 ${formatSize(info.serverBytes)}` : '서버가 모드를 바꿨어요') : `지금 ${inst.source?.versionName ?? ''}`}</span>
                </div>
                {inst.managed ? (
                  <button type="button" className="outline-button inst-primary" onClick={() => getServerMods(inst)}>
                    받기
                  </button>
                ) : (
                  <button
                    type="button"
                    className="outline-button"
                    onClick={() => {
                      setOpen(false);
                      showPage('instances');
                    }}
                  >
                    보기
                  </button>
                )}
              </div>
            ))}
            {rows && !rows.length && !checking && <p className="versions upd-none">서버 모드와 모드팩은 모두 최신이에요.</p>}
            <div className="upd-row">
              <span className={`icon upd-lead${launcher.status === 'ready' ? ' ready' : ''}`} aria-hidden="true">
                {launcher.status === 'ready' ? '' : ''}
              </span>
              <div className="upd-text">
                <strong>런처</strong>
                <span className="versions">{launcherLine}</span>
              </div>
              {launcher.status === 'ready' && (
                <button type="button" className="outline-button inst-primary" disabled={Boolean(blocked)} title={blocked} onClick={() => window.launcher.installUpdate()}>
                  다시 시작
                </button>
              )}
            </div>
          </div>,
          document.body,
        )}
    </>
  );
}
