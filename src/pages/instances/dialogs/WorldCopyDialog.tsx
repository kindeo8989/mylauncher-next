// 월드를 다른 인스턴스로 복사 (AD): 받을 인스턴스를 고르면 Rust(game/safety/world_check.rs)가 level.dat을 읽어
// 버전·모드가 맞는지 먼저 알려 주고, 사용자가 [복사]를 눌러야 복사한다. 원본 월드는 그대로 둔다.
import { useEffect, useState } from 'react';
import { Dropdown } from '../../../components/Dropdown';
import { useInstances } from '../../../lib/instances/instancesStore';
import { useLast } from '../../../lib/useLast';
import { worldLabel } from '../../../lib/instances/worlds';
import { invoke } from '../../../lib/tauri';
import { showToast } from '../../../lib/toast';
import { useDialog } from '../parts';
import type { Instance, WorldCheck, WorldCopyResult } from '../types';

const SHOW = 8; // 빠진 모드는 이만큼만 보이고 나머지는 개수로

function names(list: string[]) {
  return list.length > SHOW ? `${list.slice(0, SHOW).join(', ')} 외 ${list.length - SHOW}개` : list.join(', ');
}

export default function WorldCopyDialog({ inst, world, title, onClose }: { inst: Instance; world: string | null; title: string; onClose: () => void }) {
  const open = world !== null;
  const ref = useDialog(open);
  const { list } = useInstances();
  const others = list.filter((i) => i.id !== inst.id);
  const [to, setTo] = useState('');
  const [res, setRes] = useState<WorldCheck | null>(null);
  const [busy, setBusy] = useState(false);
  // 닫히며 흐려지는 동안에도 마지막 글을 그대로 보인다
  const label = useLast(world === null ? null : worldLabel(title, world));
  const busyLook = useLast(open ? busy : null);

  useEffect(() => {
    if (open) setTo((o) => (others.some((i) => i.id === o) ? o : (others[0]?.id ?? '')));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, inst.id]);

  useEffect(() => {
    if (!open || !to || world === null) return;
    setRes(null);
    let stale = false;
    invoke<WorldCheck>('world_check', { id: inst.id, name: world, to }).then(
      (r) => !stale && setRes(r),
      () => !stale && setRes({ ok: false, error: '월드를 읽지 못했어요.' }),
    );
    return () => {
      stale = true;
    };
  }, [open, to, world, inst.id]);

  const target = others.find((i) => i.id === to);
  const ok = res?.ok ? res : null;
  const missing = ok?.missing ?? [];
  const missingOther = ok?.missingOther ?? [];
  const risky = Boolean(ok && (ok.newer || missing.length));

  const copy = async () => {
    if (world === null || !to) return;
    setBusy(true);
    try {
      const r = await invoke<WorldCopyResult>('inst_world_copy', { id: inst.id, name: world, to });
      if (!r.ok) return showToast(r.error ?? '복사하지 못했어요.', true);
      showToast(`'${r.to}'에 '${worldLabel(title, r.world ?? world)}' 월드를 복사했어요.`);
      onClose();
    } catch {
      showToast('복사하지 못했어요.', true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog wcopy-dialog" aria-labelledby="wcopy-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="wcopy-title">다른 인스턴스로 월드 복사</h2>
        {others.length === 0 ? (
          <p className="versions">복사할 다른 인스턴스가 없어요.</p>
        ) : (
          <div className="cmp-pick">
            <span className="ex-label" id="wcopy-to-l">
              '{label}' →
            </span>
            <Dropdown value={to} onChange={setTo} labelledBy="wcopy-to-l" options={others.map((i) => ({ value: i.id, label: i.name }))} />
          </div>
        )}
        {res && !res.ok && <p className="versions bad" role="alert">{res.error}</p>}
        {!res && to && <p className="versions">월드를 살펴보는 중…</p>}
        {ok && (
          <ul className="wcopy-checks">
            {ok.newer && (
              <li className="bad">
                더 새 버전({ok.mcFrom})에서 만든 월드예요. {ok.mcTo}에서 열면 월드가 망가질 수 있어요.
              </li>
            )}
            {ok.older && (
              <li>
                옛 버전({ok.mcFrom})에서 만든 월드예요. {ok.mcTo}로 열면 바뀌고, 그 뒤로는 옛 버전에서 열 수 없어요. (원본은 그대로 남아요)
              </li>
            )}
            {ok.loader === 'fabric' && <li>Fabric으로 만든 월드라 어떤 모드를 썼는지 알 수 없어요.</li>}
            {missing.length > 0 && (
              <li className="bad">
                블록·아이템을 넣은 모드 {missing.length}개가 '{target?.name}'에 없어요. 그 모드의 블록·아이템은 사라져요: {names(missing)}
              </li>
            )}
            {missingOther.length > 0 && (
              <li>
                그 밖에 이 월드에서 쓰던 모드 {missingOther.length}개가 없어요 (블록을 넣지 않는 모드라 대개 괜찮아요): {names(missingOther)}
              </li>
            )}
            {!ok.newer && !ok.older && !missing.length && !missingOther.length && ok.loader !== 'fabric' && <li>버전과 모드가 맞아요.</li>}
          </ul>
        )}
        <div className="logout-foot">
          <button type="button" className="secondary-button" disabled={Boolean(busyLook)} onClick={onClose}>
            닫기
          </button>
          <button type="button" className={risky ? 'danger-button' : undefined} disabled={busyLook || !ok || !to} onClick={copy}>
            {busyLook ? '복사하는 중…' : risky ? '그래도 복사' : '복사'}
          </button>
        </div>
      </div>
    </dialog>
  );
}
