// 모드팩 섞기 창 (V, Rust mods/tools/merge.rs): 이 인스턴스(A)에 다른 인스턴스(B)의 모드를 더한 새 인스턴스를 만든다. 원본 둘은 그대로.
// 같은 버전·로더끼리만. 버전이 다른 모드는 새 버전이 기본이고 바꿀 수 있다. 고르기를 바꿀 때마다 Rust에 다시 물어 생길 문제를 보인다.
import { useEffect, useMemo, useState } from 'react';
import { Dropdown } from '../../../components/Dropdown';
import { reloadInstances, useInstances } from '../../../lib/instances/instancesStore';
import { josa } from '../../../lib/josa';
import { invoke } from '../../../lib/tauri';
import { showToast } from '../../../lib/toast';
import { useDialog } from '../parts';
import type { CompareMod, Instance, MergeCreated, MergePick, MergePreview, MergeRow } from '../types';

const ver = (m: CompareMod | null) => (m ? (m.version ?? m.file) + (m.enabled ? '' : ' (꺼짐)') : '');

export default function MergeDialog({ inst, open, onClose }: { inst: Instance; open: boolean; onClose: () => void }) {
  const ref = useDialog(open);
  const { list } = useInstances();
  // 같은 버전·로더의 다른 인스턴스만 (서버 인스턴스 빼고)
  const others = list.filter((i) => i.id !== inst.id && !i.managed && i.mcVersion === inst.mcVersion && i.loader === inst.loader);
  const [other, setOther] = useState('');
  const [picks, setPicks] = useState<Record<string, MergePick>>({});
  const [res, setRes] = useState<MergePreview | null>(null);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [showSame, setShowSame] = useState(false);

  useEffect(() => {
    if (!open) return;
    setOther((o) => (others.some((i) => i.id === o) ? o : (others[0]?.id ?? '')));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, inst.id]);
  useEffect(() => {
    setPicks({});
    setRes(null);
    const b = list.find((i) => i.id === other);
    setName(b ? `${inst.name} + ${b.name}`.slice(0, 60) : '');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [other, inst.id]);

  // 고르기를 바꾸면 잠시 뒤 다시 물어 문제를 새로 본다
  useEffect(() => {
    if (!open || !other) return;
    let stale = false;
    const t = setTimeout(() => {
      const list = Object.entries(picks).map(([key, pick]) => ({ key, pick }));
      invoke<MergePreview>('inst_merge_preview', { a: inst.id, b: other, picks: list }).then(
        (r) => !stale && setRes(r),
        () => !stale && setRes({ ok: false, error: '살펴보지 못했어요.' }),
      );
    }, 250);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  }, [open, other, inst.id, picks]);

  const rows = useMemo(() => res?.rows ?? [], [res]);
  const pickOf = (r: MergeRow): MergePick => picks[r.key] ?? r.pick;
  const setPick = (r: MergeRow, p: MergePick) => setPicks((cur) => ({ ...cur, [r.key]: p }));
  const same = rows.filter((r) => r.kind === 'same');
  const differ = rows.filter((r) => r.kind === 'differ');
  const onlyA = rows.filter((r) => r.kind === 'onlyA');
  const onlyB = rows.filter((r) => r.kind === 'onlyB');
  const bName = res?.b?.name ?? '';

  const create = async () => {
    setBusy(true);
    try {
      const list = Object.entries(picks).map(([key, pick]) => ({ key, pick }));
      const r = await invoke<MergeCreated>('inst_merge_create', { a: inst.id, b: other, picks: list, name }).catch((): MergeCreated => ({ ok: false, error: '만들지 못했어요.' }));
      if (!r.ok) return showToast(r.error ?? '만들지 못했어요.', true);
      void reloadInstances();
      showToast(`'${r.name}' 인스턴스를 만들었어요. 모드 ${r.mods}개를 넣었어요. 인스턴스 목록에서 열 수 있어요.`);
      onClose();
    } finally {
      setBusy(false);
    }
  };

  const onlyList = (items: MergeRow[], side: 'a' | 'b') => (
    <ul className="cmp-list">
      {items.map((r) => (
        <li key={r.key}>
          <label>
            <input type="checkbox" checked={pickOf(r) !== 'none'} disabled={busy} onChange={(e) => setPick(r, e.target.checked ? side : 'none')} /> {r.name}
          </label>
          <small title={(side === 'a' ? r.a : r.b)?.file}>{ver(side === 'a' ? r.a : r.b)}</small>
        </li>
      ))}
    </ul>
  );

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog cmp-dialog" aria-labelledby="merge-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="merge-title">다른 인스턴스와 섞기</h2>
        <p className="versions">두 인스턴스의 모드를 합친 새 인스턴스를 만들어요. 원래 인스턴스 둘은 그대로 둬요. 월드는 가져오지 않아요.</p>
        {others.length === 0 ? (
          <p className="versions">
            섞을 수 있는 인스턴스가 없어요. 마인크래프트 {inst.mcVersion}·같은 모드 로더인 인스턴스끼리 섞을 수 있어요.
          </p>
        ) : (
          <div className="cmp-pick">
            <span className="ex-label" id="merge-other-l">
              {inst.name} +
            </span>
            <Dropdown value={other} onChange={setOther} labelledBy="merge-other-l" options={others.map((i) => ({ value: i.id, label: i.name }))} />
          </div>
        )}
        {res && !res.ok && <p className="versions bad" role="alert">{res.error}</p>}
        {!res && other && <p className="versions">모드를 살펴보는 중… (모드가 많으면 처음엔 조금 걸려요)</p>}
        {res?.ok && (
          <div className="cmp-body cmp-grow">
            <h3>
              모드{' '}
              <small>
                넣을 모드 {res.count}개 · 같음 {same.length} · 버전 다름 {differ.length} · 한쪽에만 {onlyA.length + onlyB.length}
              </small>
            </h3>
            {res.a && res.b && res.a.loaderVersion !== res.b.loaderVersion && (
              <p className="versions cmp-warn" role="note">
                모드 로더 버전이 달라요 ({res.a.loaderVersion} ↔ {res.b.loaderVersion}). 새 인스턴스는 {res.a.name}의 {res.a.loaderVersion}을 써요.
              </p>
            )}
            {(res.problems?.length ?? 0) > 0 && (
              <div className="crash-causes">
                <p className="crash-causes-head">이대로 섞으면 생길 문제</p>
                {res.problems!.map((p, i) => (
                  <div className="crash-cause" key={i}>
                    <b>{p.title}</b>
                    {p.files.length > 0 && <span>{p.files.join(', ')}</span>}
                  </div>
                ))}
              </div>
            )}
            {(res.clash?.length ?? 0) > 0 && <p className="versions cmp-warn">파일 이름이 겹쳐서 {bName} 쪽 {res.clash!.join(', ')}은 넣지 않아요.</p>}

            {differ.length > 0 && (
              <>
                <h4>버전이 달라요 (새 버전이 기본)</h4>
                <ul className="cmp-list">
                  {differ.map((r) => (
                    <li key={r.key}>
                      <span>{r.name}</span>
                      <Dropdown
                        value={pickOf(r)}
                        onChange={(v) => setPick(r, v as MergePick)}
                        ariaLabel={`${r.name} 고르기`}
                        fit
                        options={[
                          { value: 'a', label: `${ver(r.a)} (${res.a?.name ?? 'A'})` },
                          { value: 'b', label: `${ver(r.b)} (${bName})` },
                          { value: 'none', label: '넣지 않기' },
                        ]}
                      />
                    </li>
                  ))}
                </ul>
              </>
            )}
            <div className="cmp-cols">
              <div>
                <h4>
                  {res.a?.name}에만 ({onlyA.length})
                </h4>
                {onlyA.length ? onlyList(onlyA, 'a') : <p className="versions">없어요</p>}
              </div>
              <div>
                <h4>
                  {bName}에만 ({onlyB.length})
                </h4>
                {onlyB.length ? onlyList(onlyB, 'b') : <p className="versions">없어요</p>}
              </div>
            </div>
            {same.length > 0 && (
              <button type="button" className="link-button" onClick={() => setShowSame((s) => !s)}>
                같은 모드 {same.length}개 {showSame ? '접기' : '보기'}
              </button>
            )}
            {showSame && (
              <ul className="cmp-list">
                {same.map((r) => (
                  <li key={r.key}>
                    <span>{r.name}</span>
                    <small>{ver(r.a)}</small>
                  </li>
                ))}
              </ul>
            )}
            <label className="inst-field">
              <span>새 인스턴스 이름</span>
              <input className="text-input" value={name} maxLength={60} disabled={busy} onChange={(e) => setName(e.target.value)} />
            </label>
            <p className="versions">설정 파일(config 등)은 {res.a?.name} 것을 먼저 쓰고, {bName}에만 있는 파일을 더해요. 메모리 등 실행 설정은 {josa(res.a?.name ?? '', '을/를')} 따라요.</p>
          </div>
        )}
        <div className="logout-foot">
          <button type="button" className="secondary-button" disabled={busy} onClick={onClose}>
            닫기
          </button>
          <button type="button" disabled={busy || !res?.ok || !res.count || !name.trim()} onClick={() => void create()}>
            {busy ? '만드는 중…' : '섞어서 만들기'}
          </button>
        </div>
      </div>
    </dialog>
  );
}
