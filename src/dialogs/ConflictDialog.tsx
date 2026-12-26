// 실행 전 모드 확인 창 (H): 플레이를 누르면 게임을 켜기 직전에 mods 폴더를 살펴(Rust mods/check/conflicts.rs) 문제가 있을 때만 뜬다.
// 막지는 않는다: 줄마다 [고치기], 아래에 [그래도 시작] [모드 칸 열기] [취소].
// 같은 문제로 [그래도 시작]을 두 번 고르면, 다음부터 "이 경고 다시 보지 않기" 칸을 보인다 (이 PC에만 기억).
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { fetchCheckerFiles } from '../lib/mods/checker';
import { conflictRequests, type ModProblem } from '../lib/play/playDialogs';
import { modCheckIgnored, openFind, openInstanceManage } from '../lib/play/playFlow';
import { getPlayActions } from '../lib/play/playStore';
import { invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import { closeDialog } from '../lib/ui';

const FIX_LABEL: Record<NonNullable<ModProblem['fix']>, string> = {
  trashOlder: '오래된 것 빼기',
  trashUnfit: '맞는 것만 남기기',
  disable: '끄기',
  enable: '켜기',
  findMissing: '찾기',
};
const KIND_LABEL: Record<ModProblem['kind'], string> = { duplicate: '같은 모드', missing: '빠진 모드', loader: '다른 로더', version: '다른 버전' };
const SHOW_FILES = 3;

function counts(id: string): Record<string, number> {
  try {
    const v = JSON.parse(localStorage.getItem(`mylauncher:modcheck-count:${id}`) ?? '{}') as unknown;
    return v && typeof v === 'object' ? (v as Record<string, number>) : {};
  } catch {
    return {};
  }
}

export default function ConflictDialog() {
  const request = useSyncExternalStore(conflictRequests.subscribe, conflictRequests.get);
  const dialog = useRef<HTMLDialogElement>(null);
  const [rows, setRows] = useState<ModProblem[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [hide, setHide] = useState(false);
  const [extra, setExtra] = useState(0); // 모드팩이 따로 받으라고 적어 둔 파일 중 없는 수
  const id = request.data?.instanceId ?? '';

  useEffect(() => {
    if (!request.seq || !request.data) return;
    setRows(request.data.problems);
    setHide(false);
    setBusy(null);
    setExtra(0);
    void invoke<{ ok: boolean; count?: number }>('packs_checker_count', { id: request.data.instanceId }).then((r) => setExtra(r.count ?? 0));
    if (!dialog.current?.open) dialog.current?.showModal();
  }, [request.seq, request.data]);

  const seen = id ? counts(id) : {};
  const canHide = rows.some((p) => (seen[p.key] ?? 0) >= 2);

  const fix = async (p: ModProblem) => {
    if (p.fix === 'findMissing') {
      await closeDialog(dialog.current!);
      openFind({ kind: 'mods', id, query: p.modId ?? '' });
      return;
    }
    setBusy(p.key);
    try {
      const r = await invoke<{ ok: boolean; message?: string; error?: string; gone?: string[] }>('mods_fix_conflict', { id, key: p.key });
      if (!r.ok) return showToast(r.error ?? '고치지 못했어요.', true);
      showToast(r.message ?? '고쳤어요.');
      window.dispatchEvent(new CustomEvent('mylauncher:inst-files', { detail: id }));
      // 빠지거나 꺼진 파일 때문에 뜬 다른 줄("필요한 모드가 없어요" 등)도 더는 해당 없다. "같은 모드"는 하나만 남으면 해당 없다
      const gone = new Set(r.gone ?? []);
      const left = (x: ModProblem) => x.files.filter((f) => !gone.has(f)).length;
      setRows((list) => list.filter((x) => x.key !== p.key && left(x) >= (x.kind === 'duplicate' ? 2 : 1)));
    } catch {
      showToast('고치지 못했어요.', true);
    } finally {
      setBusy(null);
    }
  };

  // 받은 뒤에는 창을 닫는다. 플레이를 다시 누르면 남은 문제를 새로 확인한다
  const fetchExtra = async () => {
    setBusy('checker');
    const ok = await fetchCheckerFiles(id);
    setBusy(null);
    if (ok) await closeDialog(dialog.current!);
  };

  const startAnyway = async () => {
    if (rows.length) {
      const c = counts(id);
      for (const p of rows) c[p.key] = (c[p.key] ?? 0) + 1;
      try {
        localStorage.setItem(`mylauncher:modcheck-count:${id}`, JSON.stringify(c));
        if (hide) localStorage.setItem(`mylauncher:modcheck-ignore:${id}`, JSON.stringify([...new Set([...modCheckIgnored(id), ...rows.map((p) => p.key)])]));
      } catch {
        // 기억하지 못해도 게임은 켠다
      }
    }
    await closeDialog(dialog.current!);
    getPlayActions().launch('play', { skipModCheck: true });
  };

  const openMods = async () => {
    await closeDialog(dialog.current!);
    void openInstanceManage(id, 'mods');
  };

  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog fr-dialog" aria-labelledby="conflict-title">
      <div className="notice-dialog-body">
        <h2 id="conflict-title">{rows.length ? '모드에 문제가 있을 수 있어요' : '다 고쳤어요'}</h2>
        <p className="versions">{rows.length ? '이대로 켜면 튕길 수 있어요. 고치거나, 그래도 시작할 수 있어요.' : '이제 시작해도 돼요.'}</p>
        {extra > 0 && (
          <div className="mc-row">
            <div className="mc-text">
              <span>이 모드팩은 파일 {extra}개를 CurseForge에서 따로 받아야 해요.</span>
              <small>받은 뒤 플레이를 다시 눌러 주세요.</small>
            </div>
            <button type="button" className="outline-button inst-primary" disabled={busy !== null} onClick={fetchExtra}>
              {busy === 'checker' ? '받는 중…' : '자동으로 받기'}
            </button>
          </div>
        )}
        {rows.length > 0 && (
          <ul className="mc-list">
            {rows.map((p) => (
              <li key={p.key} className="mc-row">
                <div className="mc-text">
                  <small>{KIND_LABEL[p.kind]}</small>
                  <span>{p.title}</span>
                  {p.files.length > 0 && (
                    <small className="mc-files" title={p.files.join('\n')}>
                      {p.files.slice(0, SHOW_FILES).join(' · ')}
                      {p.files.length > SHOW_FILES && ` 외 ${p.files.length - SHOW_FILES}개`}
                    </small>
                  )}
                </div>
                {p.fix && (
                  <button type="button" className="outline-button" disabled={busy !== null} onClick={() => fix(p)}>
                    {busy === p.key ? '고치는 중…' : FIX_LABEL[p.fix]}
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
        {canHide && rows.length > 0 && (
          <label className="mc-hide">
            <input type="checkbox" checked={hide} onChange={(e) => setHide(e.target.checked)} />이 경고 다시 보지 않기 (이 인스턴스)
          </label>
        )}
        <div className="logout-foot">
          <button type="button" className="secondary-button" disabled={busy !== null} onClick={() => closeDialog(dialog.current!)}>
            취소
          </button>
          <button type="button" className="secondary-button" disabled={busy !== null} onClick={openMods}>
            모드 칸 열기
          </button>
          <button type="button" className="outline-button inst-primary" disabled={busy !== null} onClick={startAnyway}>
            {rows.length ? '그래도 시작' : '시작'}
          </button>
        </div>
      </div>
    </dialog>
  );
}
