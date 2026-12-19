import { useEffect, useRef, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { invoke } from '../../lib/tauri';
import TranslatableText from '../../components/TranslatableText';
import { afterFade, closeDialog } from '../../lib/ui';
import { type PackVersion } from '../instances/types';
import { TYPE_LABEL } from './labels';
import { type Found } from './useFindSearch';
import { Log, day, versionName } from './detailTypes';

// ---- 바뀐 점 ----
export function Changes({ hit, versions, version, setVersion }: { hit: Found; versions: PackVersion[]; version: string; setVersion: (id: string) => void }) {
  const [logs, setLogs] = useState<Record<string, Log>>({});
  const cur = logs[version];
  useEffect(() => {
    if (!version || logs[version]) return;
    let stale = false;
    invoke<Log>('packs_changelog', { provider: hit.provider, projectId: hit.id, versionId: version })
      .catch((e): Log => ({ ok: false, error: String(e) }))
      .then((r) => !stale && setLogs((l) => ({ ...l, [version]: r })));
    return () => {
      stale = true;
    };
  }, [version, logs, hit.provider, hit.id]);
  const v = versions.find((x) => x.id === version);
  return (
    <div className="pd-changes">
      <div className="pd-tools">
        <span className="pd-space"></span>
        <span id="pd-lver" className="versions">
          버전
        </span>
        <Dropdown value={version} onChange={setVersion} labelledBy="pd-lver" options={versions.map((x) => ({ value: x.id, label: versionName(x) }))} />
      </div>
      <article className="card pd-log">
        <header>
          <h2>{v ? versionName(v) : ''}</h2>
          <p className="versions">{v ? [day(v.date), TYPE_LABEL[v.type] ?? v.type, v.mc.slice(0, 2).join(', ')].filter(Boolean).join(' · ') : ''}</p>
        </header>
        {!cur ? <p className="versions">불러오는 중…</p> : !cur.ok ? <p className="versions bad" role="alert">{cur.error}</p> : cur.text?.trim() ? <div className="m-load"><TranslatableText text={cur.text} format={cur.format ?? 'md'} /></div> : <p className="versions">이 버전은 바뀐 점을 적어 두지 않았어요.</p>}
      </article>
    </div>
  );
}

// 버전 줄의 [바뀐 점]: 칸을 옮기지 않고 그 버전의 바뀐 점을 창으로 띄운다
export function LogDialog({ hit, version, onClose }: { hit: Found; version: PackVersion; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [log, setLog] = useState<Log | null>(null);
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  useEffect(() => {
    let stale = false;
    invoke<Log>('packs_changelog', { provider: hit.provider, projectId: hit.id, versionId: version.id })
      .catch((e): Log => ({ ok: false, error: String(e) }))
      .then((r) => !stale && setLog(r));
    return () => {
      stale = true;
    };
  }, [hit.provider, hit.id, version.id]);
  return (
    <dialog ref={dialog} className="notice-dialog pd-log-dialog" aria-labelledby="pd-log-title" onClose={() => afterFade(dialog.current, onClose)}>
      <div className="notice-dialog-body">
        <header>
          <h2 id="pd-log-title">{versionName(version)} 바뀐 점</h2>
          <p className="versions">{[day(version.date), TYPE_LABEL[version.type] ?? version.type, version.mc.slice(0, 2).join(', ')].filter(Boolean).join(' · ')}</p>
        </header>
        <div className="pd-log-text">
          {!log ? <p className="versions">불러오는 중…</p> : !log.ok ? <p className="versions bad" role="alert">{log.error}</p> : log.text?.trim() ? <TranslatableText text={log.text} format={log.format ?? 'md'} /> : <p className="versions">이 버전은 바뀐 점을 적어 두지 않았어요.</p>}
        </div>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => closeDialog(dialog.current!)}>
            닫기
          </button>
        </div>
      </div>
    </dialog>
  );
}
