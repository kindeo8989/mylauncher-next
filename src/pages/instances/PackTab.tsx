// 인스턴스 설정의 "모드팩" 칸: 지금 버전, 바꿀 버전 고르기, 버전마다 바뀐 점.
import { useEffect, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { invoke } from '../../lib/tauri';
import { newsDate } from '../../lib/newsFeed';
import { TYPE_LABEL } from '../find/labels';
import { PROVIDER_LABEL, type Instance, type PackVersion } from './types';

interface Log {
  version: string;
  date?: string;
  notes: string[];
}

export default function PackTab({ inst, latest, busy, onUpdate }: { inst: Instance; latest?: string; busy: boolean; onUpdate: (versionId: string) => void }) {
  const src = inst.source!;
  const [versions, setVersions] = useState<PackVersion[] | null>(null);
  const [version, setVersion] = useState('');
  const [logs, setLogs] = useState<Log[] | null>(null);
  const [error, setError] = useState('');

  useEffect(() => {
    let stale = false;
    invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider: src.provider, projectId: src.projectId })
      .then((r) => {
        if (stale) return;
        if (!r.ok || !r.versions) return setError(r.error ?? '버전 목록을 받지 못했어요.');
        setVersions(r.versions);
      })
      .catch((e) => !stale && setError(String(e)));
    window.launcher.getPatchNotes('pack', false, inst.id).then((r: { entries?: Log[] }) => !stale && setLogs(r.entries ?? []), () => !stale && setLogs([]));
    return () => {
      stale = true;
    };
  }, [inst.id, src.provider, src.projectId]);

  // 처음 고른 것: 이 인스턴스에 맞는 새 버전(같은 마인크래프트 버전), 없으면 지금 버전
  useEffect(() => {
    if (versions) setVersion(versions.some((v) => v.id === latest) ? latest! : src.versionId);
  }, [versions, latest, src.versionId]);

  const cur = versions?.findIndex((v) => v.id === src.versionId) ?? -1;
  const at = versions?.findIndex((v) => v.id === version) ?? -1;
  const otherMc = at >= 0 && !versions![at].mc.includes(inst.mcVersion);
  // 고른 버전부터 보여 준다. 변경 내역에 그 버전이 없으면 가장 최근 것들
  const from = at >= 0 && logs ? logs.findIndex((l) => l.version === versions![at].number || l.version === versions![at].name) : -1;
  const same = version === src.versionId;
  const label = (v: PackVersion, n: number) => `${v.number || v.name}${v.type !== 'release' ? ` (${TYPE_LABEL[v.type] ?? v.type})` : ''} · ${v.mc.slice(0, 2).join(', ')}${v.id === src.versionId ? ' · 지금 버전' : cur > 0 && n < cur ? ' · 새 버전' : ''}`;

  return (
    <div className="settings-panel">
      <h2 className="tab-title">모드팩</h2>
      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>지금 {src.versionName}</h2>
            <p className="versions">
              {PROVIDER_LABEL[src.provider] ?? src.provider} · {src.title || inst.name}
            </p>
          </div>
          {versions && versions.length > 0 && (
            <div className="pack-pick">
              <span id="pack-ver" className="sr-only">
                바꿀 버전
              </span>
              <Dropdown value={version} onChange={setVersion} labelledBy="pack-ver" disabled={busy} options={versions.map((v, n) => ({ value: v.id, label: label(v, n) }))} />
              <button type="button" className="outline-button inst-primary" disabled={busy || same || !version} onClick={() => onUpdate(version)}>
                {same ? (latest ? '지금 버전' : '최신이에요') : cur >= 0 && at > cur ? '이 버전으로' : '업데이트'}
              </button>
            </div>
          )}
        </div>
        {otherMc && <p className="versions">마인크래프트 버전이 {versions![at].mc.join(', ')}(으)로 바뀌는 버전이에요. 월드를 먼저 백업해 두면 좋아요.</p>}
        {error && <p className="versions bad">{error}</p>}
        {!versions && !error && <p className="versions">버전을 확인하는 중…</p>}
      </div>
      <div className="card">
        <h2>{from >= 0 ? '바뀐 점' : '최근 바뀐 점'}</h2>
        {logs === null ? (
          <p className="versions">불러오는 중…</p>
        ) : logs.length ? (
          <div className="pack-logs">
            {logs.slice(Math.max(from, 0), Math.max(from, 0) + 4).map((l) => (
              <section key={l.version}>
                <h3>
                  {l.version}
                  {l.date && <small>{newsDate(l.date)}</small>}
                </h3>
                {l.notes.length ? (
                  <ul>
                    {l.notes.map((n, i) => (
                      <li key={i}>{n}</li>
                    ))}
                  </ul>
                ) : (
                  <p className="versions">바뀐 내용이 따로 적혀 있지 않아요.</p>
                )}
              </section>
            ))}
          </div>
        ) : (
          <p className="versions">바뀐 점을 적어 두지 않은 모드팩이에요.</p>
        )}
      </div>
    </div>
  );
}
