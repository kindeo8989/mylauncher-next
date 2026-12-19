// 간단한 확인 창들: 같이 켜기 확인(secondLaunchRequests)과 일반 확인(confirmRequests).
// 취소·창 밖 누르기·Esc는 아무것도 하지 않고 닫는다. 확인을 눌러야 onOk가 돈다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { confirmRequests, secondLaunchRequests, type ConfirmRequest } from '../lib/play/playDialogs';
import { closeDialog } from '../lib/ui';

function Confirm({ id, req, seq }: { id: string; req: ConfirmRequest | null; seq: number }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [extra, setExtra] = useState(false);
  useEffect(() => {
    if (!seq) return;
    setExtra(Boolean(req?.extra?.checked));
    if (!dialog.current?.open) dialog.current?.showModal();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [seq]);
  const ok = () => {
    const run = req?.onOk;
    const on = extra;
    void closeDialog(dialog.current!);
    run?.(on);
  };
  return (
    <dialog ref={dialog} id={id} className="notice-dialog logout-dialog" aria-labelledby={`${id}-title`}>
      <div className="notice-dialog-body">
        <h2 id={`${id}-title`}>{req?.title ?? ''}</h2>
        {req?.lines.map((l, i) => (
          <p key={i} className="versions">
            {l}
          </p>
        ))}
        {req?.extra && (
          <label className="logout-option">
            <input type="checkbox" checked={extra} onChange={(e) => setExtra(e.target.checked)} />
            <span>{req.extra.label}</span>
          </label>
        )}
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => closeDialog(dialog.current!)}>
            취소
          </button>
          <button className={req?.danger ? 'danger-button' : undefined} type="button" onClick={ok}>
            {req?.okLabel}
          </button>
        </div>
      </div>
    </dialog>
  );
}

export default function ConfirmDialog() {
  const second = useSyncExternalStore(secondLaunchRequests.subscribe, secondLaunchRequests.get);
  const general = useSyncExternalStore(confirmRequests.subscribe, confirmRequests.get);
  const secondReq: ConfirmRequest | null = second.data
    ? { title: '다른 게임이 켜져 있어요', lines: [...second.data.lines, '그래도 지금 켤까요?'], okLabel: '그래도 켜기', onOk: second.data.onOk }
    : null;
  return (
    <>
      <Confirm id="second-launch-dialog" req={secondReq} seq={second.seq} />
      <Confirm id="confirm-dialog" req={general.data} seq={general.seq} />
    </>
  );
}
