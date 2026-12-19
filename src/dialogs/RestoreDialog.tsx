// "서버 기준으로 되돌리기" 창 (RPG 서버 인스턴스 전용). 서버 모드 화면과 튕김 안내 창의 버튼이 playFlow.openRestoreServer()로 연다.
// 먼저 바뀔 것을 보여 주고(dry run), 확인하면 실제로 되돌린다: 직접 넣은 모드는 휴지통으로, 꺼진 필수 모드는 다시 켜고, 모자라거나 다른 서버 모드는 다시 받는다.
// 골라 쓰는 모드의 선택과 config 폴더는 건드리지 않는다.
import { useEffect, useRef, useState } from 'react';
import { loadModList } from '../lib/mods/modsStore';
import { invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import { closeDialog } from '../lib/ui';

interface Plan {
  ok: boolean;
  error?: string;
  trash?: string[];
  enable?: string[];
  redownload?: string[];
}

const SHOW = 12;

function Group({ title, items }: { title: string; items: string[] }) {
  if (!items.length) return null;
  return (
    <div className="rs-group">
      <b>
        {title} ({items.length}개)
      </b>
      <ul>
        {items.slice(0, SHOW).map((n) => (
          <li key={n}>{n}</li>
        ))}
        {items.length > SHOW && <li>… 외 {items.length - SHOW}개</li>}
      </ul>
    </div>
  );
}

export default function RestoreDialog() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');

  useEffect(() => {
    const open = () => {
      setPlan(null);
      setMessage('');
      setBusy(false);
      if (!dialog.current?.open) dialog.current?.showModal();
      invoke<Plan>('mods_restore_server', { dryRun: true }).then(setPlan, (e) => setPlan({ ok: false, error: String(e) }));
    };
    window.addEventListener('mylauncher:restore-server', open);
    return () => window.removeEventListener('mylauncher:restore-server', open);
  }, []);

  const total = (plan?.trash?.length ?? 0) + (plan?.enable?.length ?? 0) + (plan?.redownload?.length ?? 0);

  const run = async () => {
    setBusy(true);
    setMessage('');
    try {
      const r = await invoke<Plan>('mods_restore_server', { dryRun: false });
      if (!r.ok) return setMessage(r.error ?? '되돌리지 못했어요.');
      await closeDialog(dialog.current!);
      showToast('서버 기준으로 되돌렸어요. 직접 넣은 모드는 휴지통에 있어요.');
      loadModList(true);
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog" aria-labelledby="restore-title">
      <div className="notice-dialog-body">
        <h2 id="restore-title">서버 기준으로 되돌릴까요?</h2>
        <p className="versions">서버 모드 폴더를 서버 목록과 똑같이 맞춰요. 골라 쓰는 모드의 선택과 config 폴더는 그대로 둬요.</p>
        {plan === null && <p className="versions">바뀔 것을 확인하는 중…</p>}
        {plan && !plan.ok && <p className="versions bad m-step" role="alert">{plan.error}</p>}
        {plan?.ok && total === 0 && <p className="versions m-step">이미 서버와 같아요. 바꿀 것이 없어요.</p>}
        {plan?.ok && total > 0 && (
          <div className="rs-list m-step">
            <Group title="직접 넣은 모드 → 휴지통" items={plan.trash ?? []} />
            <Group title="꺼 둔 필수 모드 → 다시 켜기" items={plan.enable ?? []} />
            <Group title="없거나 다른 서버 모드 → 다시 받기" items={plan.redownload ?? []} />
          </div>
        )}
        {message && (
          <p className="versions bad" role="alert">
            {message}
          </p>
        )}
        <div className="logout-foot">
          <button className="secondary-button" type="button" disabled={busy} onClick={() => closeDialog(dialog.current!)}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" disabled={busy || !plan?.ok || total === 0} onClick={run}>
            {busy ? '되돌리는 중…' : '서버 기준으로 되돌리기'}
          </button>
        </div>
      </div>
    </dialog>
  );
}
