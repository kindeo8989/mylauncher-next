// 버전 올리기 도우미 (T): 고른 버전으로 옮기면 모드마다 새 버전이 있는지 먼저 보여 주고,
// [복제해서 옮기기]를 누르면 Rust(mods/tools/upgrade.rs)가 새 인스턴스를 만든다. 원본 인스턴스는 그대로 둔다.
import { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { josa } from '../../../lib/josa';
import { reloadInstances } from '../../../lib/instances/instancesStore';
import { inTauri, invoke } from '../../../lib/tauri';
import { showToast } from '../../../lib/toast';
import { useLast } from '../../../lib/useLast';
import { useDialog } from '../parts';
import { loaderLabel, type Instance, type UpgradeCheck, type UpgradeRunResult, type UpgradeStatus } from '../types';

export interface UpgradeTarget {
  mc: string;
  loader: string;
  lv: string;
}

const LABEL: Record<UpgradeStatus, string> = { ok: '있음', missing: '없음', unknown: '모름', blocked: '직접 받기' };

export default function UpgradeDialog({ inst, target, onClose }: { inst: Instance; target: UpgradeTarget | null; onClose: () => void }) {
  const open = target !== null;
  const ref = useDialog(open);
  const [res, setRes] = useState<UpgradeCheck | null>(null);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState('');
  // 닫히며 흐려지는 동안에도 마지막 글을 그대로 보인다
  const shown = useLast(target);
  const busyLook = useLast(open ? busy : null);

  useEffect(() => {
    if (!target) return;
    setRes(null);
    setName('');
    let stale = false;
    invoke<UpgradeCheck>('inst_upgrade_check', { id: inst.id, mc: target.mc, loader: target.loader, loaderVersion: target.lv }).then(
      (r) => !stale && setRes(r),
      () => !stale && setRes({ ok: false, error: '모드를 확인하지 못했어요.' }),
    );
    return () => {
      stale = true;
    };
  }, [target, inst.id]);

  useEffect(() => {
    if (!busy || !inTauri) return;
    const off = listen<string>('inst:upgrade-progress', (e) => setProgress(e.payload));
    return () => {
      void off.then((f) => f());
    };
  }, [busy]);

  const ok = res?.ok ? res : null;
  const rows = ok?.rows ?? [];
  const sum = ok?.summary;
  const left = sum ? sum.missing + sum.unknown + sum.blocked : 0;
  const to = shown ? `${shown.mc} · ${loaderLabel(shown.loader)} ${shown.lv}` : '';

  const run = async () => {
    if (!target) return;
    setBusy(true);
    setProgress('');
    try {
      const r = await invoke<UpgradeRunResult>('inst_upgrade_run', { id: inst.id, mc: target.mc, loader: target.loader, loaderVersion: target.lv, name });
      if (!r.ok) return showToast(r.error ?? '옮기지 못했어요.', true);
      await reloadInstances();
      const off = r.summary ? r.summary.missing + r.summary.unknown + r.summary.blocked : 0;
      showToast(`'${r.name}' 인스턴스를 만들었어요.${off ? ` 모드 ${off}개는 꺼 둔 채로 넣었어요.` : ''}`);
      onClose();
    } catch {
      showToast('옮기지 못했어요.', true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog cmp-dialog" aria-labelledby="upg-title" data-busy={busy ? 'true' : undefined} onClose={() => !busy && onClose()}>
      <div className="notice-dialog-body">
        <h2 id="upg-title">다른 버전으로 옮기기</h2>
        <p className="versions">
          {josa(`'${inst.name}'`, '을/를')} 복제해서 {josa(to, '으로/로')} 옮겨요. 원본은 그대로 남아요. 월드·설정도 복사해요.
        </p>
        <label className="inst-field">
          <span>새 인스턴스 이름</span>
          <input className="text-input" value={name} maxLength={60} placeholder={shown ? `${inst.name} (${shown.mc})` : ''} disabled={Boolean(busyLook)} onChange={(e) => setName(e.target.value)} />
        </label>
        {res && !res.ok && <p className="versions bad" role="alert">{res.error}</p>}
        {!res && <p className="versions">모드마다 새 버전이 있는지 찾는 중… (모드가 많으면 조금 걸려요)</p>}
        {ok && sum && (
          <>
            <p className="versions">
              모드 {rows.length}개 중 새 버전 있음 {sum.ok}개
              {left > 0 && ` · 없음·모름 ${left}개는 지우지 않고 꺼 둔 채로 복사해요`}
              {!ok.curseforgeChecked && ' · 이번에는 Modrinth만 확인했어요'}
            </p>
            {rows.length > 0 && (
              <table className="cmp-table upg-table">
                <thead>
                  <tr>
                    <th>지금 파일</th>
                    <th>새 버전</th>
                    <th>새 파일</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((r) => (
                    <tr key={r.file} className={r.status === 'ok' ? undefined : 'diff'}>
                      <td title={r.file}>{r.file}</td>
                      <td title={r.note}>
                        {LABEL[r.status]}
                        {r.source && <small> · {r.source === 'modrinth' ? 'Modrinth' : 'CurseForge'}</small>}
                      </td>
                      <td title={r.newFile ?? r.note}>{r.newFile ?? r.note}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            <p className="versions">새 버전이 따로 필요로 하는 모드는 아직 자동으로 넣지 않아요. 처음 켤 때 빠진 모드가 있다고 나오면 찾기에서 넣어 주세요.</p>
          </>
        )}
        <div className="logout-foot">
          {busyLook && <span className="versions">{progress || '옮기는 중…'}</span>}
          <button type="button" className="secondary-button" disabled={Boolean(busyLook)} onClick={onClose}>
            닫기
          </button>
          <button type="button" disabled={busyLook || !ok} onClick={run}>
            {busyLook ? '옮기는 중…' : '복제해서 옮기기'}
          </button>
        </div>
      </div>
    </dialog>
  );
}
