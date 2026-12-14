// 튕김 모아 보기 창 (O, Rust game/play/crash_groups.rs): 같은 원인으로 튕긴 것을 묶어 "4번 · 마지막 어제 · 관련 모드" 목록으로 보인다.
// 지난번에 고친 방법(튕긴 뒤 잘 돌기 전까지 바꾼 모드)이 있으면 같이 보인다. 로그 화면의 [튕김 기록]으로 연다.
import { useEffect, useRef, useState } from 'react';
import { invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import { closeDialog } from '../lib/ui';

interface Group {
  fp: string;
  title: string;
  mods: string[];
  count: number;
  first: string;
  last: string;
  instances: string[];
  fixes: string[];
}

function ago(iso: string) {
  const t = Date.parse(iso);
  if (!t) return '';
  const days = Math.floor((Date.now() - t) / 86_400_000);
  if (days <= 0) return '오늘';
  if (days === 1) return '어제';
  if (days < 30) return `${days}일 전`;
  return new Date(t).toLocaleDateString('ko-KR');
}

export default function CrashGroupsDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [groups, setGroups] = useState<Group[] | null>(null);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) {
      d.showModal();
      setGroups(null);
      invoke<{ ok: boolean; groups?: Group[] }>('crash_groups_list').then(
        (r) => setGroups(r.groups ?? []),
        () => setGroups([]),
      );
    }
    if (!open && d.open) d.close();
  }, [open]);

  const clear = async () => {
    await invoke('crash_groups_clear').catch(() => {});
    setGroups([]);
    showToast('튕김 기록을 지웠어요.');
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog cmp-dialog" aria-labelledby="cg-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="cg-title">튕김 기록</h2>
        <p className="versions">같은 원인으로 튕긴 것을 하나로 묶었어요. 원인은 오류 기록으로 짐작한 것이라 틀릴 수 있어요.</p>
        {!groups && <p className="versions">읽는 중…</p>}
        {groups?.length === 0 && <p className="versions">아직 튕긴 기록이 없어요.</p>}
        {groups && groups.length > 0 && (
          <ul className="cg-list">
            {groups.map((g) => (
              <li key={g.fp}>
                <strong title={g.title}>{g.title}</strong>
                <small>
                  {g.count}번 튕김 · 마지막 {ago(g.last)}
                  {g.instances.length > 0 && ` · ${g.instances.join(', ')}`}
                  {g.mods.length > 0 && ` · 관련 모드: ${g.mods.slice(0, 4).join(', ')}`}
                </small>
                {g.fixes[0] && <small className="cg-fix">지난번에 고친 방법: {g.fixes[0]}</small>}
              </li>
            ))}
          </ul>
        )}
        <div className="logout-foot">
          <button type="button" className="secondary-button" disabled={!groups?.length} onClick={clear}>
            기록 지우기
          </button>
          <button type="button" className="outline-button inst-primary" onClick={() => closeDialog(ref.current!)}>
            닫기
          </button>
        </div>
      </div>
    </dialog>
  );
}
