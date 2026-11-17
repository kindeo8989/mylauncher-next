// 모드팩 찾기 창: Modrinth·CurseForge·FTB에서 찾아 버전을 골라 설치한다.
import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { Dropdown } from '../../components/Dropdown';
import { count, loaderLabel, type Hit, type PackVersion } from './types';
import { InstIcon, useDialog } from './parts';

// ---- 모드팩 찾기 ----
export function PackDialog({ open, onClose, onStarted }: { open: boolean; onClose: () => void; onStarted: (title: string) => void }) {
  const ref = useDialog(open);
  const [providers, setProviders] = useState<{ curseforge: boolean; curseforgeKeyFile: string }>({ curseforge: false, curseforgeKeyFile: '' });
  const [provider, setProvider] = useState<'modrinth' | 'curseforge' | 'ftb'>('modrinth');
  const [query, setQuery] = useState('');
  const [hits, setHits] = useState<Hit[]>([]);
  const [total, setTotal] = useState(0);
  const [note, setNote] = useState('');
  const [picked, setPicked] = useState<Hit | null>(null);
  const [versions, setVersions] = useState<PackVersion[]>([]);
  const [version, setVersion] = useState('');
  const seq = useRef(0);

  useEffect(() => {
    if (open) invoke<{ curseforge: boolean; curseforgeKeyFile: string }>('packs_providers').then(setProviders).catch(() => {});
  }, [open]);

  const search = useCallback(
    async (offset: number) => {
      const mine = ++seq.current;
      setNote('찾는 중...');
      try {
        const r = await invoke<{ ok: boolean; error?: string; hits?: Hit[]; total?: number }>('packs_search', { provider, query, offset });
        if (mine !== seq.current) return;
        if (!r.ok || !r.hits) {
          setNote(r.error ?? '찾지 못했어요.');
          if (!offset) setHits([]);
          return;
        }
        setHits((old) => (offset ? [...old, ...r.hits!] : r.hits!));
        setTotal(r.total ?? 0);
        setNote(r.hits.length || offset ? '' : '찾는 모드팩이 없어요.');
      } catch (e) {
        if (mine === seq.current) setNote(String(e));
      }
    },
    [provider, query],
  );

  // 열 때·곳을 바꿀 때·검색어를 고칠 때(0.4초 뒤) 다시 찾는다
  useEffect(() => {
    if (!open) return;
    setPicked(null);
    // CurseForge 열쇠가 없으면 찾아봐야 같은 안내가 오류로 한 번 더 나온다: 찾지 않고 위의 안내 한 줄만 둔다
    if (provider === 'curseforge' && !providers.curseforge) {
      setHits([]);
      setNote('');
      return;
    }
    const t = setTimeout(() => search(0), 400);
    return () => clearTimeout(t);
  }, [open, search, provider, providers.curseforge]);

  const pick = async (h: Hit) => {
    setPicked(h);
    setVersions([]);
    setVersion('');
    setNote('버전 목록을 받는 중...');
    try {
      const r = await invoke<{ ok: boolean; error?: string; versions?: PackVersion[] }>('packs_versions', { provider, projectId: h.id });
      if (!r.ok || !r.versions?.length) return setNote(r.error ?? '받을 수 있는 버전이 없어요.');
      setVersions(r.versions);
      setVersion(r.versions[0].id);
      setNote('');
    } catch (e) {
      setNote(String(e));
    }
  };

  const install = async () => {
    if (!picked || !version) return;
    const r = await invoke<{ ok: boolean; error?: string }>('packs_install', { provider, projectId: picked.id, versionId: version, title: picked.title, icon: picked.icon });
    if (!r.ok) return setNote(r.error ?? '시작하지 못했어요.');
    onStarted(picked.title);
    onClose();
  };

  const chosen = versions.find((v) => v.id === version);
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog inst-dialog-wide" aria-labelledby="inst-pack-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="inst-pack-title">모드팩 찾기</h2>
        <div className="inst-pack-tools">
          <div className="filter-chips" role="group" aria-label="받을 곳">
            <button type="button" className={provider === 'modrinth' ? 'filter-chip active' : 'filter-chip'} onClick={() => setProvider('modrinth')}>
              Modrinth
            </button>
            <button type="button" className={provider === 'curseforge' ? 'filter-chip active' : 'filter-chip'} onClick={() => setProvider('curseforge')}>
              CurseForge
            </button>
            <button type="button" className={provider === 'ftb' ? 'filter-chip active' : 'filter-chip'} onClick={() => setProvider('ftb')}>
              FTB
            </button>
          </div>
          <label className="search-box">
            <span className="icon" aria-hidden="true">
              {''}
            </span>
            <input type="search" value={query} placeholder="모드팩 이름으로 찾기" onChange={(e) => setQuery(e.target.value)} />
          </label>
        </div>
        {provider === 'curseforge' && !providers.curseforge && (
          <p className="versions inst-note">
            CurseForge는 아직 쓸 수 없어요. Modrinth나 FTB에서 찾아보세요.
            <br />
            <small>
              (런처 주인용: API 열쇠를 이 파일에 한 줄로 넣고 다시 열면 돼요 · <span className="inst-mono">{providers.curseforgeKeyFile}</span>)
            </small>
          </p>
        )}
        {picked ? (
          <div className="inst-pack-detail">
            <button className="link-button" type="button" onClick={() => setPicked(null)}>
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
              <span id="inst-pack-version-label">버전</span>
              <Dropdown
                value={version}
                onChange={setVersion}
                labelledBy="inst-pack-version-label"
                disabled={!versions.length}
                options={versions.map((v) => ({ value: v.id, label: `${v.number || v.name} · ${v.mc.slice(0, 2).join(', ')} ${v.loaders.map(loaderLabel).join(', ')}` }))}
              />
            </div>
            {chosen && (
              <p className="versions">
                마인크래프트 {chosen.mc.join(', ')} · {chosen.loaders.map(loaderLabel).join(', ') || '로더 정보 없음'}
              </p>
            )}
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
          <button className="secondary-button" type="button" onClick={onClose}>
            닫기
          </button>
          {picked && (
            <button className="outline-button inst-primary" type="button" disabled={!version} onClick={install}>
              설치
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}
