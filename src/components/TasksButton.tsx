// 위쪽 줄의 ↓ 버튼과 창: 지금 받는 중인 것(게임·모드팩·런처)과 받을 수 있는 업데이트(서버 모드·모드팩·런처)를 한곳에서 본다.
// 받는 중이면 개수와 움직이는 아이콘, 받을 게 있으면 빨간 점.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { invoke } from '../lib/tauri';
import { getPlayActions, getPlayView, getUpdateState, installBlockedReason, installLauncherUpdate, subscribePlay } from '../lib/play/playStore';
import { onlyGameFailed, packDoneNow, resumeLabel, updateWait } from '../lib/instances/packResult';
import { getPackDone, getPackTask, markPackUpdate, subscribePackTask } from '../lib/instances/packTaskStore';
import { NET_WAIT, splitWait } from '../lib/instances/installTrack';
import { getExportDone, getExportTask, subscribeExport } from '../lib/instances/exportStore';
import { loadModList } from '../lib/mods/modsStore';
import { selectInstance } from '../lib/play/playFlow';
import { useInstances } from '../lib/instances/instancesStore';
import { checkUpdates, useUpdates } from '../lib/updateStore';
import { formatSize } from '../lib/format';
import { showToast } from '../lib/toast';
import { useDrop } from '../lib/useDrop';
import type { Instance } from '../pages/instances/types';
import { InstIcon } from '../pages/instances/parts';
import { G, Ico } from './Ico';

interface Task {
  key: string;
  title: string;
  sub: string;
  percent: number | null;
  cancel?: () => void;
}

export default function TasksButton() {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const launcher = useSyncExternalStore(subscribePlay, getUpdateState);
  const blocked = useSyncExternalStore(subscribePlay, installBlockedReason);
  const pack = useSyncExternalStore(subscribePackTask, getPackTask);
  const lastDone = useSyncExternalStore(subscribePackTask, getPackDone);
  const exporting = useSyncExternalStore(subscribeExport, getExportTask);
  const exportDone = useSyncExternalStore(subscribeExport, getExportDone);
  const { list } = useInstances();
  const done = lastDone && packDoneNow(lastDone.state, lastDone, list);
  const { updates, failed, checking, checkedAt } = useUpdates();
  const d = useDrop();
  const [starting, setStarting] = useState(false); // [업데이트]를 누르고 진행이 오기 전 (두 번 누르지 않게)

  // ---- 받는 중 ----
  const tasks: Task[] = [];
  // 모드팩 설치는 게임 받기와 같은 진행을 쓰므로, 설치 중에는 모드팩 한 줄만 보인다 (같은 일이 두 줄로 나오지 않게)
  if (view?.busy && !view.playing && !pack) tasks.push({ key: 'game', title: view.title, sub: view.sub, percent: view.progress, cancel: view.cancellable ? () => getPlayActions().cancel() : undefined });
  if (pack) tasks.push({ key: 'pack', title: `${pack.name} ${pack.update ? '업데이트' : '설치'}`, sub: [pack.text, splitWait(pack.detail).waiting ? NET_WAIT : pack.detail].filter(Boolean).join(' · '), percent: pack.percent, cancel: () => invoke('game_cancel') });
  if (exporting) tasks.push({ key: 'export', title: `${exporting.name} 내보내기`, sub: exporting.text, percent: exporting.percent });
  if (launcher.status === 'downloading') tasks.push({ key: 'launcher', title: `런처 ${launcher.version ?? ''} 받는 중`, sub: '다 받으면 다시 시작할 때 설치해요', percent: launcher.percent ?? null });
  const playing = Boolean(view?.playing);
  const wait = updateWait({ packName: pack?.name, playing, busy: Boolean(view?.busy) });
  const result = lastDone?.state.result;
  const left = result && onlyGameFailed(result.gameNote) && list.some((i) => i.id === result.instanceId && !i.installed) ? result.instanceId : null; // 게임 파일만 남은 인스턴스

  // ---- 받을 수 있는 업데이트 ----
  const rows = list.filter((i) => updates[i.id]?.hasUpdate);
  const unknown = list.filter((i) => failed.includes(i.id) && !updates[i.id]?.hasUpdate);
  // 아직 한 번도 안 받은 RPG 서버는 점을 켜지 않는다 (플레이 버튼이 이미 받으라고 말한다)
  const dot = rows.some((i) => i.installed || !i.managed) || launcher.status === 'ready';

  const check = () => {
    window.launcher.checkUpdate().catch(() => {});
    loadModList(true);
    checkUpdates(true);
  };
  const checkRef = useRef(check);
  checkRef.current = check;
  // 빠른 찾기의 "업데이트 확인"
  useEffect(() => {
    const on = () => {
      d.setOpen(true);
      checkRef.current();
    };
    window.addEventListener('mylauncher:check-update', on);
    const open = () => d.setOpen(true); // 플레이 자리의 "설치 중" 옆 단추
    window.addEventListener('mylauncher:open-tasks', open);
    return () => {
      window.removeEventListener('mylauncher:check-update', on);
      window.removeEventListener('mylauncher:open-tasks', open);
    };
  }, [d.setOpen]);

  // 그 인스턴스로 바꾸고 받기만 한다 (게임은 켜지 않는다): RPG 서버 모드, 모드팩을 넣은 뒤 못 받은 게임 파일
  const getOnly = async (id: string) => {
    const err = await selectInstance(id);
    if (err) showToast(err, true);
    else window.dispatchEvent(new Event('mylauncher:start-update'));
  };
  // 모드팩 [업데이트]: 묻지 않고 바로 시작한다 (월드는 그대로 둔다). 진행은 이 창의 "받는 중"에 보인다.
  const updatePack = async (i: Instance, versionId: string) => {
    if (starting) return;
    setStarting(true);
    markPackUpdate(i.id);
    const r = await invoke<{ ok: boolean; error?: string }>('packs_update', { id: i.id, versionId }).catch(() => null);
    if (!r?.ok) {
      markPackUpdate(null);
      showToast(r?.error ?? '업데이트를 시작하지 못했어요.', true);
    }
    setStarting(false);
  };

  const launcherLine =
    launcher.status === 'ready'
      ? launcher.error || `${launcher.version ?? ''} 준비됨 · 다시 시작하면 설치돼요`
      : launcher.status === 'downloading'
        ? '위에서 받는 중이에요'
        : launcher.status === 'checking'
          ? '새 버전을 확인하고 있어요…'
          : launcher.status === 'error'
            ? `확인하지 못했어요${launcher.error ? `: ${launcher.error}` : ''}`
            : launcher.status === 'dev'
              ? '개발용 실행이라 확인하지 않아요'
              : '최신이에요';
  const label = tasks.length ? `받는 중 ${tasks.length}개` : dot ? '받기 (업데이트가 있어요)' : '받기와 업데이트';

  return (
    <span className="top-wrap" ref={d.wrap}>
      <button type="button" className={`top-sq top-tasks${tasks.length ? ' busy' : ''}`} aria-haspopup="dialog" aria-expanded={d.open} title="받기와 업데이트" aria-label={label} onClick={d.toggle}>
        <Ico g={G.down} />
        {tasks.length > 0 ? <span className="top-badge m-dot">{tasks.length}</span> : dot && <span className="un" aria-hidden="true"></span>}
      </button>
      {!d.hidden && (
        <div className={`drop tasks-drop m-drop${d.closing ? ' closing' : ''}`} role="dialog" aria-label="받기와 업데이트" ref={d.panel}>
          <h2>받는 중</h2>
          {tasks.map((t) => (
            <div key={t.key} className="task-row m-rise">
              <div className="task-top">
                <strong>{t.title}</strong>
                <span className="versions">{t.percent !== null ? `${Math.round(t.percent)}%` : '…'}</span>
                {t.cancel && (
                  <button type="button" className="icon-button" title="취소" aria-label={`${t.title} 취소`} onClick={t.cancel}>
                    <Ico g={''} />
                  </button>
                )}
              </div>
              <span className={`task-bar${t.percent === null ? ' unknown' : ''}`} aria-hidden="true">
                <i style={t.percent === null ? undefined : { width: `${t.percent}%` }}></i>
              </span>
              {t.sub && <span className="versions task-sub">{t.sub}</span>}
            </div>
          ))}
          {playing && (
            <div className="task-row m-rise">
              <div className="task-top">
                <strong>게임 실행 중</strong>
              </div>
              <span className="versions task-sub">게임을 끄면 다른 인스턴스로 바꿀 수 있어요.</span>
            </div>
          )}
          {!tasks.length && !playing && <p className="versions task-empty">지금 받는 것이 없어요.</p>}
          {exportDone && !exporting && <p className={`versions task-done m-rise${exportDone.bad ? ' bad' : ''}`}>{exportDone.text}</p>}
          {done && !pack && !(view?.busy && lastDone.state.result?.gameNote) && (
            <p className={`versions task-done m-rise${done.bad ? ' bad' : ''}`}>
              {done.text}
              {left && (
                <>
                  {' '}
                  <button type="button" className="link-button" onClick={() => getOnly(left)}>
                    {resumeLabel(done.bad)}
                  </button>
                </>
              )}
            </p>
          )}

          <div className="tasks-head">
            <h2>업데이트</h2>
            <span className="versions">{checking ? '확인하는 중…' : ''}</span>
            <button type="button" className="link-button" disabled={checking} onClick={check}>
              다시 확인
            </button>
          </div>
          {rows.map((i) => {
            const u = updates[i.id];
            const to = u.latest?.number ?? u.latest?.name ?? '새 버전';
            return (
              <div key={i.id} className="upd-row">
                <InstIcon icon={i.icon} server={Boolean(i.managed)} name={i.name} />
                <div className="upd-text">
                  <strong>{i.name}</strong>
                  <span className="versions">{i.managed ? `서버 모드 ${u.serverCount ?? 0}개${u.serverBytes ? ` · ${formatSize(u.serverBytes)}` : ''}` : `모드팩 ${i.source?.versionName ?? ''} → ${to}`}</span>
                </div>
                {i.managed ? (
                  <button type="button" className="outline-button" disabled={Boolean(wait)} title={wait} onClick={() => getOnly(i.id)}>
                    받기
                  </button>
                ) : (
                  <button type="button" className="outline-button" disabled={Boolean(wait) || starting} title={wait} onClick={() => updatePack(i, u.latest!.id)}>
                    업데이트
                  </button>
                )}
              </div>
            );
          })}
          <div className="upd-row">
            <span className={`icon upd-lead${launcher.status === 'ready' ? ' ready' : ''}`} aria-hidden="true">
              {launcher.status === 'ready' ? G.down : ['error', 'dev', 'checking', 'downloading'].includes(launcher.status) ? G.refresh : G.check}
            </span>
            <div className="upd-text">
              <strong>런처</strong>
              <span className="versions">{launcherLine}</span>
            </div>
            {launcher.status === 'ready' && (
              <button type="button" className="outline-button inst-primary" disabled={Boolean(blocked)} title={blocked} onClick={installLauncherUpdate}>
                다시 시작
              </button>
            )}
          </div>
          {/* 확인하지 못한 것이 있으면 "모두 최신"이라고 하지 않는다 */}
          {unknown.length > 0 ? (
            <p className="versions upd-none" role="status">
              {unknown.length === 1 ? `'${unknown[0].name}'은 새 버전을 확인하지 못했어요.` : `인스턴스 ${unknown.length}개(${unknown.map((i) => i.name).join(', ')})는 새 버전을 확인하지 못했어요.`}
            </p>
          ) : (
            !rows.length && checkedAt > 0 && list.length > 0 && <p className="versions upd-none">인스턴스는 모두 최신이에요.</p>
          )}
        </div>
      )}
    </span>
  );
}
