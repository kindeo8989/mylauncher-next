// 새 인스턴스 만들기 창: 마인크래프트 버전과 모드 로더(버전)를 고른다.
import { useEffect, useMemo, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { Dropdown } from '../../components/Dropdown';
import { LOADERS, loaderLabel, type ListResult, type Loader, type LoaderVersion, type McVersion } from './types';
import { useDialog } from './parts';

// ---- 새 인스턴스 만들기 ----
export function CreateDialog({ open, onClose, onCreated }: { open: boolean; onClose: () => void; onCreated: (r: ListResult) => void }) {
  const ref = useDialog(open);
  const [name, setName] = useState('');
  const [versions, setVersions] = useState<McVersion[]>([]);
  const [snapshots, setSnapshots] = useState(false);
  const [query, setQuery] = useState(''); // 버전 찾기 칸 (목록이 100개가 넘어서)
  const [mc, setMc] = useState('');
  const [loader, setLoader] = useState<Loader>('vanilla');
  const [loaderVersions, setLoaderVersions] = useState<LoaderVersion[]>([]);
  const [lv, setLv] = useState('');
  const [note, setNote] = useState(''); // 마인크래프트 버전 목록·만들기 안내
  const [loaderNote, setLoaderNote] = useState(''); // 모드 로더 버전 목록 안내 (바닐라로 돌아오면 지운다)
  const [busy, setBusy] = useState(false);

  // 열 때 마인크래프트 버전 목록을 받는다
  useEffect(() => {
    if (!open || versions.length) return;
    setNote('버전 목록을 받는 중...');
    invoke<{ ok: boolean; error?: string; versions?: McVersion[]; latest?: { release: string } }>('versions_minecraft')
      .then((r) => {
        if (!r.ok || !r.versions) return setNote(r.error ?? '버전 목록을 받지 못했어요.');
        setVersions(r.versions);
        setMc(r.latest?.release ?? r.versions[0]?.id ?? '');
        setNote('');
      })
      .catch((e) => setNote(String(e)));
  }, [open, versions.length]);

  // 마인크래프트 버전이나 로더를 바꾸면 로더 버전 목록을 다시 받는다
  useEffect(() => {
    setLoaderVersions([]);
    setLv('');
    setLoaderNote('');
    if (!open || loader === 'vanilla' || !mc) return;
    let stale = false;
    setLoaderNote(`${loaderLabel(loader)} 버전 목록을 받는 중...`);
    invoke<{ ok: boolean; error?: string; versions?: LoaderVersion[] }>('versions_loader', { loader, mcVersion: mc })
      .then((r) => {
        if (stale) return;
        if (!r.ok || !r.versions) return setLoaderNote(r.error ?? '목록을 받지 못했어요.');
        setLoaderVersions(r.versions);
        setLv((r.versions.find((v) => v.recommended) ?? r.versions[0])?.version ?? '');
        setLoaderNote(r.versions.length ? '' : `마인크래프트 ${mc}에서 쓸 수 있는 ${loaderLabel(loader)} 버전이 없어요.`);
      })
      .catch((e) => !stale && setLoaderNote(String(e)));
    return () => {
      stale = true;
    };
  }, [open, loader, mc]);

  // 버전 찾기에 맞는 버전이 있으면 그중 첫 번째(가장 새것)를 바로 고른다 (지금 고른 버전이 이미 맞으면 그대로)
  useEffect(() => {
    const q = query.trim();
    if (!q || mc.includes(q)) return;
    const first = versions.find((v) => (v.type === 'release' || (snapshots && v.type === 'snapshot')) && v.id.includes(q));
    if (first) setMc(first.id);
  }, [query, versions, snapshots, mc]);

  const shown = useMemo(() => {
    const q = query.trim();
    return versions.filter((v) => v.id === mc || ((v.type === 'release' || (snapshots && v.type === 'snapshot')) && (!q || v.id.includes(q))));
  }, [versions, snapshots, mc, query]);
  const ready = name.trim() !== '' && mc !== '' && (loader === 'vanilla' || lv !== '') && !busy;
  // 만들기가 왜 안 눌리는지 한 줄로 알려 준다 (받는 중 안내가 있으면 그것을 먼저 보여 준다)
  const why = busy ? '' : name.trim() === '' ? '이름을 적으면 만들 수 있어요.' : mc === '' ? '마인크래프트 버전을 골라 주세요.' : loader !== 'vanilla' && lv === '' ? `${loaderLabel(loader)} 버전을 골라 주세요.` : '';
  const status = note || loaderNote || why;

  const create = async () => {
    setBusy(true);
    try {
      const r = await invoke<ListResult>('instance_create', { name, mcVersion: mc, loader, loaderVersion: loader === 'vanilla' ? '' : lv });
      if (!r.ok) return setNote(r.error ?? '만들지 못했어요.');
      setName('');
      onCreated(r);
      onClose();
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog" aria-labelledby="inst-create-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="inst-create-title">새 인스턴스</h2>
        <label className="inst-field">
          <span>이름</span>
          <input className="text-input" value={name} maxLength={60} placeholder="예: 친구들과 바닐라" onChange={(e) => setName(e.target.value)} />
        </label>
        <div className="inst-field">
          <span id="inst-mc-label">마인크래프트 버전</span>
          {/* 고른 버전(왼쪽)과 목록을 줄이는 찾기 칸(오른쪽, 돋보기)을 한 줄에 둔다. 두 칸이 위아래로 있으면 입력 칸이 두 개처럼 보여 헷갈린다 */}
          <div className="inst-version-row">
          <Dropdown
            value={mc}
            onChange={setMc}
            labelledBy="inst-mc-label"
            options={shown.map((v) => ({ value: v.id, label: `${v.id}${v.type === 'snapshot' ? ' (테스트 버전)' : ''}` }))}
          />
          <label className="search-box inst-version-search">
            <span className="icon" aria-hidden="true">{''}</span>
            <input type="search" value={query} placeholder="찾기 (예: 1.20)" aria-label="마인크래프트 버전 찾기" onChange={(e) => setQuery(e.target.value)} />
          </label>
          </div>
        </div>
        <label className="inst-check">
          <input type="checkbox" checked={snapshots} onChange={(e) => setSnapshots(e.target.checked)} />
          <span>테스트 버전도 보기</span>
        </label>
        <div className="inst-field">
          <span>모드 로더</span>
          <div className="filter-chips inst-loaders" role="group" aria-label="모드 로더">
            {LOADERS.map((l) => (
              <button key={l.id} type="button" className={l.id === loader ? 'filter-chip active' : 'filter-chip'} aria-pressed={l.id === loader} onClick={() => setLoader(l.id)}>
                {l.label}
              </button>
            ))}
          </div>
        </div>
        {/* 바닐라일 때도 자리는 그대로 두고 보이지만 않게 한다 (창 높이가 들쭉날쭉하지 않게) */}
        {(
          <div className="inst-field" style={loader === 'vanilla' ? { visibility: 'hidden' } : undefined} aria-hidden={loader === 'vanilla'}>
            <span id="inst-lv-label">{loader === 'vanilla' ? '모드 로더 버전' : `${loaderLabel(loader)} 버전`}</span>
            <Dropdown
              value={lv}
              onChange={setLv}
              labelledBy="inst-lv-label"
              disabled={loader === 'vanilla' || !loaderVersions.length}
              options={loaderVersions.map((v) => ({ value: v.version, label: `${v.version}${v.recommended ? ' (추천)' : ''}` }))}
            />
          </div>
        )}
        <p className="versions inst-note" role="status">
          {status}
        </p>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={onClose}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" disabled={!ready} onClick={create}>
            만들기
          </button>
        </div>
      </div>
    </dialog>
  );
}
