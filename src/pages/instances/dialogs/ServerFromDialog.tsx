// "이 인스턴스로 서버 만들기" 창: 같은 마인크래프트 버전·모드 로더로 서버를 만들고 모드를 복사한다.
// 손님(클라이언트) 전용 모드는 서버를 망가뜨릴 수 있어 처음부터 빠져 있다 (Modrinth에서 확인한 것만).
import { useEffect, useState } from 'react';
import { openServers } from '../../../lib/play/serverFlow';
import { reloadServers } from '../../../lib/play/serverStore';
import { invoke } from '../../../lib/tauri';
import { showToast } from '../../../lib/toast';
import { useDialog } from '../parts';
import { loaderLabel, type Instance } from '../types';

interface ModRow {
  file: string;
  name?: string;
  clientOnly: boolean;
  known: boolean;
}
interface Plan {
  ok: boolean;
  error?: string;
  mods?: ModRow[];
  looked?: boolean;
}

export default function ServerFromDialog({ inst, open, onClose }: { inst: Instance; open: boolean; onClose: () => void }) {
  const ref = useDialog(open);
  const [name, setName] = useState('');
  const [plan, setPlan] = useState<Plan | null>(null);
  const [skip, setSkip] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setName(`${inst.name} 서버`);
    setPlan(null);
    setSkip(new Set());
    let stale = false;
    invoke<Plan>('server_from_instance_plan', { id: inst.id })
      .then((r) => {
        if (stale) return;
        setPlan(r);
        setSkip(new Set((r.mods ?? []).filter((m) => m.clientOnly).map((m) => m.file)));
      })
      .catch(() => {
        if (!stale) setPlan({ ok: false, error: '모드 목록을 읽지 못했어요. 창을 닫고 다시 열어 주세요.' });
      });
    return () => {
      stale = true;
    };
  }, [open, inst.id, inst.name]);

  const mods = plan?.mods ?? [];
  const toggle = (file: string) =>
    setSkip((s) => {
      const n = new Set(s);
      if (n.has(file)) n.delete(file);
      else n.add(file);
      return n;
    });

  const make = async () => {
    setBusy(true);
    try {
      const r = await invoke<{ ok: boolean; error?: string; created?: string; copied?: number; failed?: string[] }>('server_from_instance', { id: inst.id, name, skip: [...skip] });
      if (!r.ok) return showToast(r.error ?? '서버를 만들지 못했어요.', true);
      reloadServers();
      onClose();
      const failed = r.failed ?? [];
      if (failed.length > 0) {
        const shown = failed.slice(0, 3).join(', ') + (failed.length > 3 ? ` 외 ${failed.length - 3}개` : '');
        showToast(`서버를 만들었어요. 모드 ${r.copied ?? 0}개를 넣었지만, ${failed.length}개는 넣지 못했어요: ${shown}. 다른 프로그램이 쓰고 있는지 확인하고 서버의 모드 칸에서 직접 넣어 주세요.`, true);
      } else {
        showToast(`서버를 만들었어요. 모드 ${r.copied ?? 0}개를 넣고 서버 파일을 받는 중이에요.`);
      }
      openServers(r.created, 'console');
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog ex-dialog" aria-labelledby="sf-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="sf-title">이 인스턴스로 서버 만들기</h2>
        <p className="versions">
          {inst.mcVersion} · {inst.loader === 'vanilla' ? '바닐라' : loaderLabel(inst.loader)} 서버를 만들어요. 월드와 설정은 복사하지 않아요.
        </p>
        <label className="ex-block">
          <span className="ex-label">서버 이름</span>
          <input className="text-input" value={name} maxLength={60} aria-label="서버 이름" onChange={(e) => setName(e.target.value)} />
        </label>
        {inst.loader !== 'vanilla' && (
          <div className="ex-block">
            <span className="ex-label">넣을 모드 {plan ? `(${mods.length - skip.size}/${mods.length})` : ''}</span>
            <div className="ex-tree">
              {!plan ? (
                <p className="versions ex-wait">모드를 확인하는 중…</p>
              ) : !plan.ok ? (
                <p className="versions bad" role="alert">{plan.error}</p>
              ) : mods.length === 0 ? (
                <p className="versions ex-wait">넣을 모드가 없어요.</p>
              ) : (
                mods.map((m) => (
                  <label key={m.file} className="ex-row" title={m.file}>
                    <input type="checkbox" checked={!skip.has(m.file)} onChange={() => toggle(m.file)} />
                    <span>
                      {m.name ?? m.file}
                      {m.clientOnly && <small> · 손님 전용이라 뺐어요</small>}
                      {!m.known && <small> · 확인 못 함</small>}
                    </span>
                  </label>
                ))
              )}
            </div>
            {plan?.ok && !plan.looked && <p className="versions">인터넷이 되지 않아 손님 전용 모드를 가리지 못했어요. 직접 골라 주세요.</p>}
          </div>
        )}
        <div className="logout-foot">
          <button type="button" className="secondary-button" onClick={onClose}>
            취소
          </button>
          <button type="button" className="outline-button inst-primary" disabled={busy || !name.trim() || (inst.loader !== 'vanilla' && !plan?.ok)} onClick={make}>
            서버 만들기
          </button>
        </div>
      </div>
    </dialog>
  );
}
