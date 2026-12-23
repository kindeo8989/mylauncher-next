import { useEffect, useState } from 'react';
import NetImg from '../../components/NetImg';
import { Dropdown } from '../../components/Dropdown';
import { G, Ico } from '../../components/Ico';
import { invoke } from '../../lib/tauri';
import { type PackVersion } from '../instances/types';
import { type Found } from './useFindSearch';
import { Item, KINDS, versionName } from './detailTypes';

// ---- 들어 있는 것 ----
export function Contents({ hit, versions, version, setVersion }: { hit: Found; versions: PackVersion[]; version: string; setVersion: (id: string) => void }) {
  const [data, setData] = useState<Record<string, { items?: Item[]; error?: string }>>({});
  const [kind, setKind] = useState('mods');
  const [query, setQuery] = useState('');
  const cur = data[version];
  useEffect(() => {
    if (!version || data[version]) return;
    let stale = false;
    invoke<{ ok: boolean; error?: string; items?: Item[] }>('packs_contents', { provider: hit.provider, projectId: hit.id, versionId: version })
      .catch((e) => ({ ok: false, error: String(e), items: undefined }))
      .then((r) => !stale && setData((d) => ({ ...d, [version]: r.ok && r.items ? { items: r.items } : { error: r.error ?? '목록을 읽지 못했어요.' } })));
    return () => {
      stale = true;
    };
  }, [version, data, hit.provider, hit.id]);

  const items = cur?.items ?? [];
  const tabs = KINDS.map((k) => ({ ...k, n: items.filter((i) => i.kind === k.id).length })).filter((k) => k.n > 0 || k.id === 'mods');
  const shownKind = tabs.some((k) => k.id === kind) ? kind : 'mods';
  const q = query.trim().toLowerCase();
  const shown = items.filter((i) => i.kind === shownKind && (!q || `${i.name ?? ''} ${i.file} ${i.author ?? ''}`.toLowerCase().includes(q)));
  const hasAuthor = shown.some((i) => i.author);

  return (
    <div className="pd-contents">
      <div className="pd-tools">
        <div className="pd-kinds" role="group" aria-label="종류">
          {tabs.map((k) => (
            <button key={k.id} type="button" className={shownKind === k.id ? 'on' : ''} aria-pressed={shownKind === k.id} onClick={() => setKind(k.id)}>
              {k.label} {cur?.items ? k.n : ''}
            </button>
          ))}
        </div>
        <label className="search-box">
          <Ico g={G.search} />
          <input type="search" value={query} placeholder="이름·파일·만든 사람으로 찾기" aria-label="들어 있는 것에서 찾기" onChange={(e) => setQuery(e.target.value)} />
        </label>
        <span id="pd-cver" className="sr-only">
          버전
        </span>
        <Dropdown value={version} onChange={setVersion} labelledBy="pd-cver" options={versions.map((v) => ({ value: v.id, label: versionName(v) }))} />
      </div>
      {!cur ? (
        <p className="versions pd-wait">목록을 읽는 중이에요… 모드팩을 통째로 받지 않고 목록만 읽어요.</p>
      ) : cur.error ? (
        <p className="versions bad pd-wait" role="alert">{cur.error}</p>
      ) : (
        <>
          {/* 줄을 누르면 그 모드의 페이지가 브라우저에서 열린다 */}
          <table className="pd-table">
            <thead>
              <tr>
                <th>이름</th>
                {hasAuthor && <th>만든 사람</th>}
                <th>파일</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((i, n) => (
                <tr key={`${i.file}:${n}`}>
                  <td>
                    <span className="pd-item">
                      <NetImg src={i.icon} alt="" loading="lazy" draggable={false} fallback={<span className="pd-noicon" aria-hidden="true">{(i.name ?? i.file).charAt(0).toUpperCase()}</span>} />
                      <span>
                        {i.url ? (
                          <button type="button" className="pd-link" title="모드 페이지 열기" onClick={() => invoke('packs_open_link', { url: i.url })}>
                            {i.name ?? i.file}
                          </button>
                        ) : (
                          <strong>{i.name ?? i.file}</strong>
                        )}
                        <small title={i.text ?? undefined}>{i.text ?? (i.bundled ? '모드팩 안에 직접 들어 있어요' : '')}</small>
                      </span>
                    </span>
                  </td>
                  {hasAuthor && <td>{i.author ?? ''}</td>}
                  <td className="pd-file" title={i.file}>
                    {i.name ? i.file : ''}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {!shown.length && <p className="versions pd-wait">{q ? '맞는 것이 없어요.' : '들어 있는 것이 없어요.'}</p>}
        </>
      )}
    </div>
  );
}
