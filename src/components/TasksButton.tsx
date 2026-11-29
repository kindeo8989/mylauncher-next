// 제목 줄의 "받는 중" 버튼과 창: 게임 받기·모드팩 설치·런처 업데이트 받기를 한곳에서 본다 (XMCL의 작업 관리자처럼).
// 하는 일이 있으면 버튼에 개수가 뜨고 아이콘이 움직인다. 창에서 바로 취소할 수 있다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { invoke } from '../lib/tauri';
import { getPlayActions, getPlayView, getUpdateState, subscribePlay } from '../lib/playStore';
import { getPackDone, getPackTask, subscribePackTask } from '../lib/packTaskStore';

interface Task {
  key: string;
  title: string;
  sub: string;
  percent: number | null;
  cancel?: () => void;
}

export default function TasksButton() {
  const view = useSyncExternalStore(subscribePlay, getPlayView);
  const update = useSyncExternalStore(subscribePlay, getUpdateState);
  const pack = useSyncExternalStore(subscribePackTask, getPackTask);
  const done = useSyncExternalStore(subscribePackTask, getPackDone);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const box = useRef<HTMLDivElement>(null);

  const tasks: Task[] = [];
  if (view?.busy && !view.playing) tasks.push({ key: 'game', title: view.title, sub: view.sub, percent: view.progress, cancel: view.cancellable ? () => getPlayActions().cancel() : undefined });
  if (pack) tasks.push({ key: 'pack', title: `${pack.name} 설치`, sub: [pack.text, pack.detail].filter(Boolean).join(' · '), percent: pack.percent, cancel: () => invoke('game_cancel') });
  if (update.status === 'downloading') tasks.push({ key: 'launcher', title: `런처 ${update.version ?? ''} 받는 중`, sub: '다 받으면 다시 시작할 때 설치해요', percent: update.percent ?? null });
  const playing = Boolean(view?.playing);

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

  const r = button.current?.getBoundingClientRect();
  return (
    <>
      <button ref={button} type="button" className={`tb-tasks${tasks.length ? ' busy' : ''}`} aria-haspopup="dialog" aria-expanded={open} title="받는 중인 것" aria-label="받는 중인 것" onClick={() => setOpen(!open)}>
        <span className="icon" aria-hidden="true">
          {''}
        </span>
        {(tasks.length > 0 || playing) && <span>받는 중</span>}
        {tasks.length > 0 && <span className="tb-badge">{tasks.length}</span>}
      </button>
      {open &&
        createPortal(
          <div ref={box} className="tasks-pop" role="dialog" aria-label="받는 중인 것" style={{ top: (r?.bottom ?? 31) + 4, right: Math.max(8, window.innerWidth - (r?.right ?? 0)) }}>
            <h2>받는 중</h2>
            {tasks.map((t) => (
              <div key={t.key} className="task-row">
                <div className="task-top">
                  <strong>{t.title}</strong>
                  <span className="versions">{t.percent !== null ? `${Math.round(t.percent)}%` : '…'}</span>
                  {t.cancel && (
                    <button type="button" className="icon-button" title="그만하기" aria-label={`${t.title} 그만하기`} onClick={t.cancel}>
                      <span className="icon" aria-hidden="true">
                        {''}
                      </span>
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
              <div className="task-row">
                <div className="task-top">
                  <strong>게임 실행 중</strong>
                </div>
                <span className="versions task-sub">게임을 끄면 다른 인스턴스로 바꿀 수 있어요.</span>
              </div>
            )}
            {!tasks.length && !playing && <p className="versions task-empty">지금 받는 것이 없어요.</p>}
            {done && !pack && <p className={`versions task-done${done.bad ? ' bad' : ''}`}>{done.text}</p>}
          </div>,
          document.body,
        )}
    </>
  );
}
