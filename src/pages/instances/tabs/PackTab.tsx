// 인스턴스 화면의 "버전"(모드팩 버전 고르기)·"바뀐 점" 칸.
import { useEffect, useState } from 'react';
import { TranslatableNotes } from '../../../components/TranslatableText';
import { invoke } from '../../../lib/tauri';
import { recall, remember } from '../../../lib/lastSeen';
import { josa } from '../../../lib/josa';
import { newsDate } from '../../../lib/news/newsFeed';
import { TYPE_LABEL } from '../../find/labels';
import { otherGame, packButton } from '../packButton';
import { PROVIDER_LABEL, loaderLabel, type Instance, type PackVersion } from '../types';

interface Log {
  version: string;
  date?: string;
  notes: string[];
  mc?: string[];
}

// 모드팩의 모든 버전을 표로 보여 주고, 눌러서 그 버전으로 바꾼다.
// 마인크래프트 버전·모드 로더는 모드팩이 정하므로 바꿀 수 없다 (직접 만든 인스턴스만 설정에서 고른다).
export function PackVersionTab({ inst, latest, busy, onUpdate }: { inst: Instance; latest?: string; busy: boolean; mcLine: string; onUpdate: (versionId: string, picked?: PackVersion) => void }) {
  const src = inst.source!;
  const [versions, setVersions] = useState<PackVersion[] | null>(null);
  const [error, setError] = useState('');
  const [showAll, setShowAll] = useState(false); // 다른 게임 버전용도 본다

  useEffect(() => {
    let stale = false;
    setVersions(null);
    setError('');
    invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider: src.provider, projectId: src.projectId })
      .then((r) => {
        if (stale) return;
        if (!r.ok || !r.versions) return setError(r.error ?? '버전 목록을 받지 못했어요.');
        setVersions(r.versions);
      })
      .catch((e) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [inst.id, src.provider, src.projectId]);

  // 처음에는 지금 게임 버전용만. 설치된 줄과 게임 버전이 안 적힌 줄은 늘 보인다
  const other = (v: PackVersion) => v.id !== src.versionId && otherGame(v.mc, inst.mcVersion);
  const hasOther = Boolean(versions?.some(other));
  const hasMine = Boolean(versions?.some((v) => !otherGame(v.mc, inst.mcVersion)));
  const anyShown = Boolean(versions?.some((v) => showAll || !other(v)));

  return (
    <div className="settings-panel">
      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>지금 {src.versionName}</h2>
            <p className="versions">
              {PROVIDER_LABEL[src.provider] ?? src.provider} · {src.title || inst.name} · 마인크래프트 버전과 모드 로더는 모드팩이 정해요
            </p>
          </div>
        </div>
        {inst.packUntracked && <p className="versions">다른 런처에서 가져온 모드팩이라, 바꿀 때 예전 파일을 지우지 못할 수 있어요. 새 버전에서 빠진 모드가 남아 있으면 모드 칸에서 지워 주세요.</p>}
        {error && <p className="versions bad" role="alert">{error}</p>}
        {!versions && !error && <p className="versions">버전을 확인하는 중…</p>}
      </div>
      {versions && !hasMine && !showAll && <p className="versions">마인크래프트 {inst.mcVersion}용 버전이 목록에 없어요.</p>}
      {hasOther && (
        <p className="versions">
          <button type="button" className="link-button" onClick={() => setShowAll(!showAll)}>
            {showAll ? '내 게임 버전만 보기' : '다른 게임 버전도 보기'}
          </button>
        </p>
      )}
      {versions && anyShown && (
        <div className="pv-table" role="table" aria-label="모드팩 버전">
          <div className="pv-row pv-head" role="row">
            <span role="columnheader">이름</span>
            <span role="columnheader">날짜</span>
            <span role="columnheader">모드 로더</span>
            <span role="columnheader">게임 버전</span>
            <span role="columnheader"></span>
          </div>
          {versions.map((v, n) => {
            if (!showAll && other(v)) return null; // 번호(n)는 전체 목록 기준이라 map 안에서 거른다
            const now = v.id === src.versionId;
            const otherMc = otherGame(v.mc, inst.mcVersion);
            return (
              <div key={v.id} className={`pv-row${now ? ' now' : ''}`} role="row">
                <span className="pv-name" role="cell">
                  {v.number || v.name}
                  {v.type !== 'release' && <small>{TYPE_LABEL[v.type] ?? v.type}</small>}
                  {v.id === latest && <small>새 버전</small>}
                </span>
                <span role="cell">{v.date ? v.date.slice(0, 10) : ''}</span>
                <span role="cell">{v.loaders.map((l) => loaderLabel(l)).join(', ')}</span>
                <span role="cell" title={otherMc ? `마인크래프트 버전이 ${josa(v.mc.join(', '), '으로/로')} 바뀌어요. 월드를 먼저 백업해 두면 좋아요.` : undefined}>
                  {v.mc.slice(0, 2).join(', ')}
                </span>
                <span className="pv-act" role="cell">
                  {now ? (
                    <em>설치됨</em>
                  ) : (
                    <button type="button" className="outline-button" disabled={busy} onClick={() => onUpdate(v.id, v)}>
                      {packButton(versions, n, src.versionId, latest, inst.mcVersion)}
                    </button>
                  )}
                </span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

// 버전마다 바뀐 점
export function PackChangesTab({ inst }: { inst: Instance }) {
  // 다시 열 때는 마지막으로 받은 것을 먼저 그린다(높이가 튀지 않게)
  const last = recall<{ logs: Log[]; fail: boolean }>(`packlogs:${inst.id}`);
  const [logs, setLogs] = useState<Log[] | null>(last?.logs ?? null);
  const [logFail, setLogFail] = useState(last?.fail ?? false); // 바뀐 점을 받지 못했다 (없는 것과 다르다)
  const [logTry, setLogTry] = useState(0);
  const [showAll, setShowAll] = useState(false); // 다른 게임 버전용도 본다 (버전 칸과 같은 방식)
  const other = (l: Log) => otherGame(l.mc, inst.mcVersion);
  const shown = (logs ?? []).filter((l) => showAll || !other(l)).slice(0, 8);

  useEffect(() => {
    let stale = false;
    window.launcher.getPatchNotes('pack', logTry > 0, inst.id).then(
      (r: { ok?: boolean; entries?: Log[] }) => {
        if (stale) return;
        const fail = !r.ok && !r.entries?.length;
        remember(`packlogs:${inst.id}`, { logs: r.entries ?? [], fail });
        setLogs(r.entries ?? []);
        setLogFail(fail);
      },
      () => {
        if (stale) return;
        remember(`packlogs:${inst.id}`, { logs: [], fail: true });
        setLogs([]);
        setLogFail(true);
      },
    );
    return () => {
      stale = true;
    };
  }, [inst.id, logTry]);

  return (
    <div className="settings-panel">
      <div className="card">
        <h2>최근 바뀐 점</h2>
        {logs === null ? (
          <p className="versions">불러오는 중…</p>
        ) : logs.length ? (
          <div className="pack-logs">
            {!shown.length && <p className="versions">최근 것 중에 마인크래프트 {inst.mcVersion}용은 없어요.</p>}
            {logs.some(other) && (
              <p className="versions">
                <button type="button" className="link-button" onClick={() => setShowAll(!showAll)}>
                  {showAll ? '내 게임 버전만 보기' : '다른 게임 버전도 보기'}
                </button>
              </p>
            )}
            {shown.map((l) => (
              <section key={l.version}>
                <h3>
                  <span title={l.version}>{l.version}</span>
                  {(l.date || other(l)) && <small>{[l.date && newsDate(l.date.slice(0, 10)), other(l) && `마인크래프트 ${l.mc!.slice(0, 2).join(', ')}`].filter(Boolean).join(' · ')}</small>}
                </h3>
                {l.notes.length ? (
                  <TranslatableNotes notes={l.notes} />
                ) : (
                  <p className="versions">바뀐 내용이 따로 적혀 있지 않아요.</p>
                )}
              </section>
            ))}
          </div>
        ) : logFail ? (
          <p className="versions">
            바뀐 점을 받지 못했어요.{' '}
            <button type="button" className="link-button" onClick={() => setLogTry((n) => n + 1)}>
              다시 받기
            </button>
          </p>
        ) : (
          <p className="versions">바뀐 점을 적어 두지 않은 모드팩이에요.</p>
        )}
      </div>
    </div>
  );
}
