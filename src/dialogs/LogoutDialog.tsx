// 로그아웃 확인 창. 바로 로그아웃하지 않고 한 번 물어본다. "계정 기록도 지우기"는 열 때마다 꺼진 상태로 시작한다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { getAccount, logout, subscribeAccount } from '../lib/accountStore';
import { showToast } from '../lib/toast';
import { closeDialog } from '../lib/ui';

export default function LogoutDialog() {
  const { logoutSeq, logoutTarget, name } = useSyncExternalStore(subscribeAccount, getAccount);
  const who = logoutTarget ? logoutTarget.name : name;
  const dialog = useRef<HTMLDialogElement>(null);
  const [clearBrowser, setClearBrowser] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (logoutSeq === 0) return;
    setClearBrowser(false);
    setError('');
    if (!dialog.current?.open) dialog.current?.showModal();
  }, [logoutSeq]);

  const ok = async () => {
    setBusy(true);
    dialog.current!.dataset.busy = 'true'; // 계정 기록을 지우는 동안(10초까지) 닫히면 화면에 옛 계정이 남아 보인다
    try {
      const { error, warning } = await logout(clearBrowser);
      delete dialog.current!.dataset.busy;
      if (error) return setError(error); // 아직 로그인 상태라서 창을 닫지 않고 이유를 보인다
      await closeDialog(dialog.current!);
      if (warning) showToast(warning, true);
    } finally {
      delete dialog.current!.dataset.busy;
      setBusy(false);
    }
  };

  return (
    <dialog ref={dialog} id="logout-dialog" className="notice-dialog logout-dialog" aria-labelledby="logout-title">
      <div className="notice-dialog-body">
        <h2 id="logout-title">{who ? `${who} 계정을 로그아웃할까요?` : '로그아웃할까요?'}</h2>
        <p className="versions">이 런처에 저장된 이 계정의 로그인 정보를 지워요. 다른 계정은 그대로예요.</p>
        <label className="logout-option">
          <input type="checkbox" id="logout-clear-browser" checked={clearBrowser} onChange={(e) => setClearBrowser(e.target.checked)} />
          <span>
            {" 이 PC에서 마이크로소프트 계정 기록도 지우기 "}
            <small>체크하지 않으면 다음 로그인 때 계정 선택 목록에 바로 보여요.</small>
          </span>
        </label>
        {error && <p className="versions bad" role="alert">{error}</p>}
        <div className="logout-foot">
          <button className="secondary-button" id="logout-cancel" type="button" disabled={busy} onClick={() => closeDialog(dialog.current!)}>취소</button>
          <button className="danger-button" id="logout-ok" type="button" disabled={busy} onClick={ok}>{busy ? '로그아웃하는 중…' : '로그아웃'}</button>
        </div>
      </div>
    </dialog>
  );
}
