// 스킨 창 (K). 안의 화면은 components/SkinPanel.tsx (설정 › 계정의 스킨 칸과 같이 쓴다).
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import SkinPanel from '../components/SkinPanel';
import { getAccount, subscribeAccount } from '../lib/accountStore';
import { closeDialog } from '../lib/ui';

export default function SkinDialog() {
  const { skinSeq } = useSyncExternalStore(subscribeAccount, getAccount);
  const dialog = useRef<HTMLDialogElement>(null);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!skinSeq) return;
    if (!dialog.current?.open) dialog.current?.showModal();
    setOpen(true);
  }, [skinSeq]);
  return (
    <dialog ref={dialog} className="notice-dialog skin-dialog" aria-labelledby="skin-title" onClose={() => setOpen(false)}>
      <div className="notice-dialog-body">
        <SkinPanel head openSeq={skinSeq} active={open} onClose={() => void closeDialog(dialog.current!)} onDone={() => closeDialog(dialog.current!)} />
      </div>
    </dialog>
  );
}
