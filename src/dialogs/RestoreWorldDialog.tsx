// "백업에서 월드 복원" 창. 설정 › 백업·되돌리기(고른 인스턴스)와 인스턴스의 월드 칸(instId)이 같이 쓴다.
// 화면은 이름 두 개만 보내고, 경로 검사와 지금 월드 옮겨 두기는 Rust(game/safety/backup.rs)가 한다.
import { useEffect, useId, useRef, useState } from 'react';
import { Dropdown } from '../components/Dropdown';
import { worldLabel } from '../lib/instances/worlds';
import { closeDialog } from '../lib/ui';
import type { Backup, RestoreResult } from '../bridge/types';

const restoreDate = (ms: number) => new Date(ms).toLocaleString('ko-KR', { dateStyle: 'medium', timeStyle: 'short' });
const labelIn = (b: Backup | undefined, world: string) => worldLabel(b?.titles?.[world] ?? world, world);
function restoreLabel(b: Backup) {
  if (b.kind === 'restore') return `${restoreDate(b.at)} · 복원 전에 옮겨 둔 월드`;
  if (b.kind === 'world') return `${restoreDate(b.at)} · '${labelIn(b, b.worlds[0])}' 직접 백업`;
  return `${restoreDate(b.at)} · ${b.from} → ${b.to} 업데이트 전`;
}

export default function RestoreWorldDialog({ instId, open, onClose, onRestored }: { instId?: string; open: boolean; onClose: () => void; onRestored: (message: string) => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [backups, setBackups] = useState<Backup[]>([]);
  const [index, setIndex] = useState('0');
  const [world, setWorld] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const worlds = backups[Number(index)]?.worlds ?? [];

  // 열 때마다 목록을 새로 읽고, 다 읽은 뒤에 창을 보인다
  useEffect(() => {
    if (!open) return;
    let stale = false;
    const show = (list: Backup[], why: string) => {
      if (stale) return;
      setBackups(list);
      setIndex('0');
      setWorld(list[0]?.worlds[0] ?? '');
      setBusy(false);
      setError(why);
      if (dialog.current && !dialog.current.open) dialog.current.showModal();
    };
    window.launcher.listBackups(instId).then(
      (list) => show(list, ''),
      () => show([], '백업 목록을 읽지 못했어요.'),
    );
    return () => {
      stale = true;
    };
  }, [open, instId]);

  const restore = async () => {
    const backup = backups[Number(index)];
    if (!backup || !world) return;
    setBusy(true);
    setError('');
    const d = dialog.current!;
    d.dataset.busy = 'true'; // 복원이 끝날 때까지 창이 닫히지 않게 한다
    let result: RestoreResult;
    try {
      result = await window.launcher.restoreWorld(backup.name, world, instId);
    } catch (e) {
      result = { ok: false, error: String((e as Error).message || e) };
    } finally {
      delete d.dataset.busy;
      setBusy(false);
    }
    if (!result.ok) return setError(result.error); // "지금 월드는 그대로예요"는 Rust가 사실일 때만 오류 글에 붙인다
    await closeDialog(d);
    const name = labelIn(backup, world);
    onRestored(result.safety ? `"${name}" 월드를 복원했어요. 이전 월드는 백업 폴더의 ${result.safety}에 옮겨 뒀어요.` : `"${name}" 월드를 복원했어요.`);
  };

  return (
    <dialog ref={dialog} className="notice-dialog logout-dialog" aria-labelledby={titleId} onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id={titleId}>백업에서 월드 복원</h2>
        <p className="versions" hidden={backups.length > 0}>
          복원할 백업이 아직 없어요. 인스턴스의 월드 칸에서 월드 옆 백업 버튼으로 만들 수 있어요. 설정에서 "업데이트 전에 월드 백업"을 켜 두면 모드팩이 바뀌기 전에도 만들어져요.
        </p>
        <div hidden={backups.length === 0}>
          <div className="restore-field">
            <span>백업</span>
            <Dropdown
              value={index}
              options={backups.map((b, i) => ({ value: String(i), label: restoreLabel(b) }))}
              ariaLabel="백업"
              field={false}
              fit
              liveKeys
              onChange={(v) => {
                setIndex(v);
                setWorld(backups[Number(v)]?.worlds[0] ?? '');
              }}
            />
          </div>
          <div className="restore-field">
            <span>월드</span>
            <Dropdown value={world} options={worlds.map((w) => ({ value: w, label: labelIn(backups[Number(index)], w) }))} ariaLabel="월드" field={false} fit liveKeys onChange={setWorld} />
          </div>
          <p className="versions">고른 월드 하나만 백업 내용으로 바뀌어요. 지금 월드는 지워지지 않고 백업 폴더의 restore-before 폴더로 옮겨 두니, 마음이 바뀌면 다시 복원할 수 있어요. 게임이 꺼져 있을 때만 할 수 있어요.</p>
        </div>
        <p className="versions" hidden={!error}>
          {error}
        </p>
        <div className="logout-foot">
          <button className="secondary-button" type="button" disabled={busy} onClick={() => closeDialog(dialog.current!)}>
            닫기
          </button>
          <button type="button" hidden={backups.length === 0} disabled={busy} onClick={restore}>
            {busy ? '복원 중…' : '복원'}
          </button>
        </div>
      </div>
    </dialog>
  );
}
