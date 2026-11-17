// 런처 업데이트 뒤 처음 켰을 때 한 번 뜨는 "바뀐 점" 창. 언제 띄울지는 옛 코드(play.ts)가 정하고, 글자는 React가 그린다(서버·공지 글이라 HTML로 넣지 않는다).
import { useEffect, useRef, useSyncExternalStore } from 'react';
import { useApp } from '../app/AppContext';
import { whatsNewRequests } from '../lib/playDialogs';
import { closeDialog } from '../lib/ui';

export default function WhatsnewDialog() {
  const request = useSyncExternalStore(whatsNewRequests.subscribe, whatsNewRequests.get);
  const { showPage } = useApp();
  const dialog = useRef<HTMLDialogElement>(null);
  const data = request.data;

  useEffect(() => {
    if (request.seq) dialog.current?.showModal();
  }, [request.seq]);

  const notes = data && data.notes.length > 0 ? data.notes : ['바뀐 내용이 따로 적혀 있지 않아요.'];
  return (
    <dialog
      ref={dialog}
      id="whatsnew-dialog"
      className="notice-dialog whatsnew-dialog"
      aria-labelledby="whatsnew-title"
      onClick={(event) => event.target === dialog.current && closeDialog(dialog.current)}
    >
      <div className="notice-dialog-body">
        <div className="notice-meta">
          <span className="chip ok">업데이트 완료</span>
          <span className="notice-date" id="whatsnew-date">{data?.date ?? ''}</span>
        </div>
        <h2 id="whatsnew-title">{data ? `런처 ${data.version}` : ''}</h2>
        <p className="versions">이번 버전에서 바뀐 점이에요</p>
        <ul className="patch-notes whatsnew-notes" id="whatsnew-notes">
          {notes.map((note, index) => (
            <li key={index}>{note}</li>
          ))}
        </ul>
        <div className="whatsnew-foot">
          <button
            className="link-button"
            id="whatsnew-all"
            type="button"
            onClick={async () => {
              await closeDialog(dialog.current!);
              showPage('patchnotes');
              window.dispatchEvent(new CustomEvent('mylauncher:patch-tab', { detail: 'launcher' })); // 런처 탭으로 (패치노트 화면이 듣는다)
            }}
          >
            전체 패치노트 보기 →
          </button>
          <button id="whatsnew-ok" type="button" onClick={() => closeDialog(dialog.current!)}>확인</button>
        </div>
      </div>
    </dialog>
  );
}
