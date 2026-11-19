// 모드 찾기 창: Modrinth에서 이 인스턴스(마인크래프트 버전 + 모드 로더)에 맞는 모드를 찾아 버전을 골라 받는다.
// 꼭 필요한 다른 모드(의존 모드)는 Rust가 같이 받는다.
import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { Dropdown } from '../../components/Dropdown';
import { count, loaderLabel, type Hit, type Instance, type InstModsResult, type ModVersion } from './types';
import { InstIcon, useDialog } from './parts';

const TYPE_LABEL: Record<string, string> = { release: '정식', beta: '베타', alpha: '알파' };

export function ModSearchDialog({ open, inst, onClose, onInstalled }: { open: boolean; inst: Instance; onClose: () => void; onInstalled: (r: InstModsResult) => void }) {
  const ref = useDialog(open);
  const [query, setQuery] = useState('');
  const [hits, setHits] = useState<Hit[]>([]);
  const [total, setTotal] = useState(0);
  const [note, setNote] = useState('');
  const [picked, setPicked] = useState<Hit | null>(null);
  const [versions, setVersions] = useState<ModVersion[]>([]);
  const [version, setVersion] = useState('');
  const [busy, setBusy] = useState(false);
  const seq = useRef(0);
  const id = inst.id;

  const search = useCallback(
    async (offset: number) => {
      const mine = ++seq.current;
      setNote('찾는 중...');
      try {
        const r = await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('inst_mod_search', { id, query, offset });
        if (mine !== seq.current) return;
        if (!r.ok || !r.hits) {
          setNote(r.error ?? '찾지 못했어요.');
          if (!offset) setHits([]);
          return;
        }
        setHits((old) => (offset ? [...old, ...r.hits!] : r.hits!));
        setTotal(r.total ?? 0);
        setNote(r.hits.length || offset ? '' : '찾는 모드가 없어요.');
      } catch (e) {
        if (mine === seq.current) setNote(String(e));
      }
    },
    [id, query],
  );

  // 열 때·검색어를 고칠 때(0.4초 뒤) 다시 찾는다
  useEffect(() => {
    if (!open) return;
    setPicked(null);
    const t = setTimeout(() => search(0), 400);
    return () => clearTimeout(t);
  }, [open, search]);

  const pick = async (h: Hit) => {
    setPicked(h);
    setVersions([]);
    setVersion('');
    setNote('버전 목록을 받는 중...');
    try {
      const r = await invoke<{ ok: boolean; error?: string; versions?: ModVersion[] }>('inst_mod_versions', { id, projectId: h.id });
      if (!r.ok || !r.versions?.length) return setNote(r.error ?? '이 인스턴스에 맞는 버전이 없어요.');
      setVersions(r.versions);
      // 정식 버전이 있으면 그중 가장 새것을 먼저 고른다
      setVersion((r.versions.find((v) => v.type === 'release') ?? r.versions[0]).id);
      setNote('');
    } catch (e) {
      setNote(String(e));
    }
  };

  const install = async () => {
    if (!picked || !version) return;
    setBusy(true);
    setNote('받는 중... 필요한 다른 모드도 같이 받아요.');
    try {
      const r = await invoke<InstModsResult>('inst_mod_install', { id, projectId: picked.id, versionId: version });
      if (!r.ok) return setNote(r.error ?? '받지 못했어요.');
      onInstalled(r);
      onClose();
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy(false);
    }
  };

  const target = `마인크래프트 ${inst.mcVersion} · ${loaderLabel(inst.loader)}`;
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog inst-dialog-wide" aria-labelledby="inst-modfind-title" onClose={() => !busy && onClose()} onCancel={(e) => busy && e.preventDefault()}>
      <div className="notice-dialog-body">
        <h2 id="inst-modfind-title">모드 찾기</h2>
        <p className="versions">Modrinth에서 {target}에 맞는 모드만 보여 줘요.</p>
        <div className="inst-pack-tools">
          <label className="search-box">
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <input type="search" value={query} placeholder="모드 이름으로 찾기" aria-label="모드 이름으로 찾기" onChange={(e) => setQuery(e.target.value)} />
          </label>
        </div>
        {picked ? (
          <div className="inst-pack-detail">
            <button className="link-button" type="button" disabled={busy} onClick={() => setPicked(null)}>
              ← 목록으로
            </button>
            <div className="inst-pack-row">
              <InstIcon icon={picked.icon} />
              <div>
                <strong>{picked.title}</strong>
                <p className="versions">{picked.description}</p>
              </div>
            </div>
            <div className="inst-field">
              <span id="inst-modfind-version-label">버전</span>
              <Dropdown
                value={version}
                onChange={setVersion}
                labelledBy="inst-modfind-version-label"
                disabled={!versions.length || busy}
                options={versions.map((v) => ({ value: v.id, label: `${v.number || v.name}${v.type !== 'release' ? ` (${TYPE_LABEL[v.type] ?? v.type})` : ''} · ${v.date.slice(0, 10)}` }))}
              />
            </div>
          </div>
        ) : (
          <ul className="inst-pack-list">
            {hits.map((h) => (
              <li key={h.id}>
                <button type="button" className="inst-pack-row inst-pack-hit" onClick={() => pick(h)}>
                  <InstIcon icon={h.icon} />
                  <span className="inst-pack-text">
                    <strong>{h.title}</strong>
                    <span className="versions">{h.description}</span>
                    <span className="versions">
                      {h.author ? `${h.author} · ` : ''}받은 수 {count(h.downloads ?? 0)}
                    </span>
                  </span>
                </button>
              </li>
            ))}
            {hits.length > 0 && hits.length < total && (
              <li>
                <button className="outline-button" type="button" onClick={() => search(hits.length)}>
                  더 보기
                </button>
              </li>
            )}
          </ul>
        )}
        <p className="versions inst-note" role="status">
          {note}
        </p>
        <div className="logout-foot">
          <button className="secondary-button" type="button" disabled={busy} onClick={onClose}>
            닫기
          </button>
          {picked && (
            <button className="outline-button inst-primary" type="button" disabled={!version || busy} onClick={install}>
              {busy ? '받는 중...' : '받기'}
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}
