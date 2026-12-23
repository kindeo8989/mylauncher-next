// RPG 서버 인스턴스의 모드 칸: 서버 모드 목록과 내 mods 폴더를 비교한 결과를 다른 인스턴스의 모드 칸과 같은 표로 보여 준다.
// 골라 쓰기(켜고 끔) · 선택 팩 · 설정 파일(내 설정 유지) · 자작 · 필수 · 직접 넣은 모드로 묶는다. 줄을 누르면 그 아래에 자세히.
// 고른 인스턴스일 때만 그리므로 켜기·끄기·받기가 바로 된다. 목록 정보는 lib/mods/modsStore.ts에 있다.
import { Fragment, useDeferredValue, useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { Dropdown } from '../components/Dropdown';
import { G, Ico } from '../components/Ico';
import { EmptyState } from '../components/EmptyState';
import { formatSize } from '../lib/format';
import { josa } from '../lib/josa';
import { byName } from '../lib/order';
import { commitModResult, getMods, loadModList, subscribeMods } from '../lib/mods/modsStore';
import { openRestoreServer } from '../lib/play/playFlow';
import { getSettingsData } from '../lib/settings/settingsStore';
import { inTauri, invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import { startSpin, stopSpin } from '../lib/ui';
import type { ModListResult, ModRow } from '../lib/mods/modTypes';
import type { Instance, ModOnline } from './instances/types';
import { ItemIcon } from './instances/ItemIcon';
import { GLYPH, MOD_PENDING, modMatches, PACK_KIND, relativeTime, RowSwitch, StatusEl } from './mods/helpers';

type SortKey = 'name' | 'author' | 'size';
type Filter = 'all' | 'optional' | 'own' | 'required';

// 표의 한 줄 (종류마다 다른 자료를 같은 모양으로 맞춘다)
interface Row {
  key: string;
  name: string;
  file: string;
  author: string;
  size: number;
  icon: string | null;
  glyph: string;
  right: ReactNode; // 줄 끝: 켜기 스위치나 상태
  more: ReactNode; // 펼쳤을 때
}

// 저장하는 동안 또 누르지 않게 막고, 저장에 실패하면 스위치를 원래 값으로 되돌린다
function SaveSwitch({ checked, label, save }: { checked: boolean; label: string; save: (want: boolean) => Promise<unknown> }) {
  const [want, setWant] = useState<boolean | null>(null);
  const change = async (next: boolean) => {
    setWant(next);
    try {
      commitModResult((await save(next)) as ModListResult);
    } catch {
      // 저장하지 못했으면 스위치를 원래 값으로 되돌린다
    }
    setWant(null);
  };
  return <RowSwitch checked={want ?? checked} label={label} disabled={want !== null} onChange={change} />;
}

export default function ModsPage({ inst, active }: { inst: Instance; active: boolean }) {
  const mods = useSyncExternalStore(subscribeMods, getMods);
  const { result, meta, checkedAt, spinning, download } = mods;
  const [filter, setFilter] = useState<Filter>('all');
  const [query, setQuery] = useState('');
  const q = useDeferredValue(query); // 글자마다 표를 다시 그리면 타자가 밀려서, 입력이 잠깐 멈췄을 때 그린다
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>({ key: 'name', desc: false });
  const [selKey, setSelKey] = useState<string | null>(null);
  const [online, setOnline] = useState<Record<string, ModOnline>>({});
  const [note, setNote] = useState('');
  const [moving, setMoving] = useState('');
  const [, setTick] = useState(0);
  const refreshButton = useRef<HTMLButtonElement>(null);

  // 모드 칸을 열 때마다 최신 상태로 다시 불러온다. F5는 서버에 다시 묻는다.
  useEffect(() => {
    if (active) loadModList(false);
  }, [active]);
  // 직접 "확인"을 눌렀을 때만 새로고침 아이콘을 돌린다
  useEffect(() => {
    const button = refreshButton.current;
    if (!button) return;
    if (spinning) startSpin(button);
    else stopSpin(button);
  }, [spinning]);
  // "마지막 확인 N분 전" 글자가 오래되지 않게 30초마다 다시 쓴다
  useEffect(() => {
    if (!active) return;
    const t = window.setInterval(() => setTick((n) => n + 1), 30_000);
    return () => window.clearInterval(t);
  }, [active]);
  // 모드 파일 안에 그림이 없으면 인터넷에서 찾은 그림으로 채운다
  useEffect(() => {
    if (!active || !inTauri || !result) return;
    let stale = false;
    invoke<{ ok: boolean; mods?: Record<string, ModOnline> }>('inst_mods_online', { id: inst.id })
      .then((r) => !stale && r.ok && r.mods && setOnline(r.mods))
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [active, inst.id, result]);

  // ---- 위쪽 상태 줄: 서버와 같은지, 받을 것이 있는지 (받는 중이면 진행 막대) ----
  const downloading = download.running && download.phase === 'prep';
  let kind = 'loading';
  let text = '모드 목록을 불러오는 중…';
  let sub = '서버에 맞춰 자동으로 받아요';
  let retry = false;
  if (downloading) {
    kind = 'busy';
    text = download.stage || '받는 중…';
    sub = '다 받으면 목록이 새로 바뀌어요';
  } else if (result && !result.ok) {
    kind = 'error';
    text = '모드 목록을 못 받았어요';
    sub = result.error;
    retry = true;
  } else if (result) {
    const checked = `마지막 확인 ${relativeTime(checkedAt)}`;
    const toGet: { size?: number }[] = [...result.required.filter((m) => m.status !== 'installed'), ...result.optional.filter((m) => m.pending === 'download'), ...result.optionalPacks.filter((p) => p.pending === 'download')];
    if (toGet.length) {
      kind = 'new';
      text = `받을 모드 ${toGet.length}개 · ${formatSize(toGet.reduce((sum, m) => sum + (m.size || 0), 0))}`;
      sub = `플레이를 누르면 자동으로 받아요 · ${checked}`;
    } else {
      kind = 'ok';
      text = `서버와 같아요 · ${result.required.length + result.optional.length}개`;
      sub = `Minecraft ${result.minecraft} · ${getSettingsData()?.info.forge ?? 'Forge 47.4.26'} · ${checked}`;
    }
    // 먼저 받아 보기를 켠 경우, 어떤 목록을 쓰는지 덧붙인다 (시험판은 문제가 있을 수 있어서)
    if (result.channel === 'preview') sub += ' · 시험판 목록';
    else if (result.previewMissing) sub += ' · 시험판 목록이 없어 정식 목록';
  }

  // ---- 줄 만들기 ----
  const list = result && result.ok ? result : null;
  const openLink = async (file: string, confirmed = false) => {
    const r = await window.launcher.openModLink(file, confirmed).catch(() => null);
    if (r?.needConfirm) return showToast(`${r.host} 사이트를 브라우저로 열어요.`, false, { label: '열기', run: () => void openLink(file, true) });
    if (!r?.ok) setNote(r?.error ?? '링크를 열지 못했어요.');
  };
  const modRow = (m: ModRow, right: ReactNode): Row => {
    const o = online[m.fileName];
    const author = m.author || o?.author || '';
    return {
      key: m.id,
      name: m.name,
      file: m.fileName,
      author,
      size: m.size,
      icon: m.icon ?? o?.icon ?? null,
      glyph: m.own ? GLYPH.star : GLYPH.box,
      right,
      more: (
        <>
          <p className="cv-desc">{m.description || o?.text || '설명이 아직 없어요.'}</p>
          <dl className="cv-info">
            <dt>파일</dt>
            <dd>{m.fileName}</dd>
            {author && (
              <>
                <dt>만든 사람</dt>
                <dd>{author}</dd>
              </>
            )}
            {m.license && (
              <>
                <dt>라이선스</dt>
                <dd>{m.license}</dd>
              </>
            )}
            {m.pending && (
              <>
                <dt>다음 시작</dt>
                <dd>{MOD_PENDING[m.pending]}</dd>
              </>
            )}
          </dl>
          {(m.link || o?.url) && (
            <button type="button" className="outline-button" onClick={() => (m.link ? openLink(m.fileName) : invoke('packs_open_link', { url: o?.url }))}>
              모드 페이지 열기
            </button>
          )}
        </>
      ),
    };
  };
  const pendingLine = (p: string | null | undefined) => (p ? <p className="versions">{MOD_PENDING[p]}</p> : null);
  // 같은 모드가 두 개인 파일을 mods-disabled 폴더로 옮긴다
  const move = async (name: string) => {
    setMoving(name);
    const r = await window.launcher.moveDuplicateMod(name).catch(() => null);
    setMoving('');
    if (r) commitModResult(r);
    setNote(!r ? '파일을 옮기지 못했어요.' : r.moveError || `${josa(name, '을/를')} mods-disabled 폴더로 옮겼어요.`);
  };
  const has = (...words: string[]) => !q.trim() || words.some((x) => x.toLowerCase().includes(q.trim().toLowerCase()));
  const dup = new Map((list?.duplicates ?? []).map((d) => [d.file, d]));
  const switchOf = (m: ModRow) => <SaveSwitch checked={m.enabled === true} label={`${m.name} 켜기`} save={(want) => window.launcher.setOptionalMod(m.id, want)} />;

  const groups: { id: string; title: string; note: string; rows: Row[] }[] = [
    {
      id: 'optional',
      title: '골라 쓰는 모드',
      note: '내 PC에만 적용돼요',
      rows: (list?.optional ?? []).filter((m) => modMatches(m, q)).map((m) => modRow(m, switchOf(m))),
    },
    {
      id: 'packs',
      title: '선택 팩',
      note: '켠 것만 받아요',
      rows: (list?.optionalPacks ?? [])
        .filter((p) => modMatches(p, q))
        .map((p) => ({
          key: `pack:${p.path}`,
          name: p.name,
          file: PACK_KIND[p.kind][0],
          author: '',
          size: p.size,
          icon: null,
          glyph: PACK_KIND[p.kind][1],
          right: <SaveSwitch checked={p.enabled} label={`${p.name} 켜기`} save={(want) => window.launcher.setOptionalPack(p.path, want)} />,
          more: (
            <>
              <p className="versions">{p.path}</p>
              {pendingLine(p.pending)}
            </>
          ),
        })),
    },
    {
      id: 'configs',
      title: '설정 파일',
      note: '서버 것으로 덮어쓸 파일이에요. 켜 두면 내 설정을 지켜요',
      rows: (list?.configs ?? [])
        .filter((c) => has(c.name))
        .map((c) => ({
          key: `config:${c.path}`,
          name: c.name,
          file: MOD_PENDING[c.pending],
          author: '',
          size: c.size,
          icon: null,
          glyph: GLYPH.config,
          right: <SaveSwitch checked={c.protected} label={`${c.name} 내 설정 유지`} save={(want) => window.launcher.setProtectedConfig(c.path, want)} />,
          more: <p className="versions">{c.path}</p>,
        })),
    },
    {
      id: 'own',
      title: '자작 모드',
      note: '서버가 자동으로 나눠 줘요',
      rows: (list?.required ?? []).filter((m) => m.own && modMatches(m, q)).map((m) => modRow(m, <StatusEl mod={m} />)),
    },
    {
      id: 'required',
      title: '필수 모드',
      note: '서버와 같아야 해서 끌 수 없어요',
      rows: (list?.required ?? []).filter((m) => !m.own && modMatches(m, q)).map((m) => modRow(m, <StatusEl mod={m} />)),
    },
    {
      id: 'others',
      title: list ? '직접 넣은 모드' : '내 PC에 있는 모드 파일',
      note: list ? '런처가 지우거나 바꾸지 않아요' : '서버 목록과 비교하지 못했어요',
      rows: (result?.others ?? [])
        .filter((f) => has(f, meta[f]?.name ?? ''))
        .map((f): Row => {
          const m = meta[f];
          const o = online[f];
          const d = dup.get(f);
          return {
            key: `file:${f}`,
            name: m?.name || o?.name || f.replace(/\.jar(\.disabled)?$/i, ''),
            file: f,
            author: m?.authors || o?.author || '',
            size: 0,
            icon: m?.icon ?? o?.icon ?? null,
            glyph: d ? GLYPH.warn : GLYPH.box,
            right: d ? (
              <button type="button" className="outline-button" title="게임 폴더의 mods-disabled 폴더로 옮겨요. 지우지 않아요." disabled={moving !== ''} onClick={() => move(f)}>
                옮기기
              </button>
            ) : null,
            more: d ? <p className="versions bad">{`서버 모드 ${d.serverMod}와 같은 모드예요. 두 개가 같이 있으면 게임이 튕길 수 있어요.`}</p> : <p className="cv-desc">{m?.description || o?.text || f}</p>,
          };
        }),
    },
  ];
  const by = (a: Row, b: Row) => (sort.key === 'size' ? a.size - b.size : byName(a[sort.key], b[sort.key])) || byName(a.name, b.name);
  const shown = groups.filter((g) => g.rows.length && (filter === 'all' || g.id === filter || (filter === 'optional' && g.id === 'packs')));
  const total = shown.reduce((n, g) => n + g.rows.length, 0);
  const head = (id: SortKey, label: string, className?: string) => (
    <th className={className} aria-sort={sort.key === id ? (sort.desc ? 'descending' : 'ascending') : undefined}>
      <button type="button" onClick={() => setSort((s) => (s.key === id ? { key: id, desc: !s.desc } : { key: id, desc: id === 'size' }))}>
        {label}
        <Ico g={sort.key !== id ? '' : sort.desc ? G.chevDown : G.chevUp} />
      </button>
    </th>
  );

  return (
    <div className="cv">
      <div className="mods-pill srv-status" data-kind={kind} role="status">
        <span className="mods-pill-dot" aria-hidden="true"></span>
        <span className="icon mods-pill-icon" aria-hidden="true">
          {G.down}
        </span>
        <span className="srv-status-text">
          <strong>{text}</strong>
          <span className="versions">{sub}</span>
        </span>
        <span className="mods-pill-bar" aria-hidden="true">
          <span style={{ transform: `scaleX(${downloading && download.progress != null ? download.progress / 100 : 0})` }}></span>
        </span>
        {retry && (
          <button type="button" className="outline-button" onClick={() => loadModList(true)}>
            다시 시도
          </button>
        )}
        <button type="button" className="outline-button" title="직접 넣은 모드는 휴지통으로, 서버 모드는 목록과 똑같이 맞춰요" disabled={download.running} onClick={openRestoreServer}>
          서버 기준으로 되돌리기
        </button>
      </div>
      <div className="cv-tool">
        <label className="search-box">
          <Ico g={G.search} />
          <input type="search" placeholder="모드 이름으로 찾기" aria-label="모드 이름으로 찾기" autoComplete="off" value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <span id="srv-filter" className="sr-only">
          모드 종류
        </span>
        <Dropdown
          value={filter}
          onChange={(v) => setFilter(v as Filter)}
          labelledBy="srv-filter"
          options={[
            { value: 'all', label: '모두' },
            { value: 'optional', label: '골라 쓰기' },
            { value: 'own', label: '자작' },
            { value: 'required', label: '필수' },
          ]}
        />
        <button type="button" className="fm-sq" ref={refreshButton} title="서버 모드 확인" aria-label="서버 모드 확인" disabled={mods.loading} onClick={() => loadModList(true)}>
          <Ico g={G.refresh} />
        </button>
        <button
          type="button"
          className="fm-sq"
          title="폴더 열기"
          aria-label="폴더 열기"
          onClick={() =>
            Promise.resolve(window.launcher.openModsFolder())
              .then((e) => e && setNote('폴더를 열지 못했어요.'))
              .catch(() => setNote('폴더를 열지 못했어요.'))
          }
        >
          <Ico g={G.folder} />
        </button>
      </div>
      {note && (
        <p className="versions cv-note" role="status">
          {note}
        </p>
      )}
      <div className="ct-scroll">
        {result === null ? (
          <p className="versions cv-pad">목록을 읽는 중…</p>
        ) : !total ? (
          list && (
            <EmptyState>
              <p className="versions">찾는 모드가 없어요.</p>
            </EmptyState>
          )
        ) : (
          <table className="ct-table">
            <thead>
              <tr>
                {head('name', `이름 (${total})`)}
                {head('author', '만든 사람', 'ct-author')}
                {head('size', '크기', 'ct-size')}
                <th className="ct-state">상태</th>
              </tr>
            </thead>
            {shown.map((g) => (
              <tbody key={g.id}>
                <tr className="ct-group">
                  <td colSpan={4}>
                    <strong>{g.title}</strong> {g.rows.length}개 · {g.note}
                  </td>
                </tr>
                {[...g.rows].sort((a, b) => (sort.desc ? by(b, a) : by(a, b))).map((r) => (
                  <Fragment key={r.key}>
                    <tr className={selKey === r.key ? 'sel' : ''} onClick={() => setSelKey(selKey === r.key ? null : r.key)}>
                      <td className="ct-name">
                        <div>
                          <ItemIcon icon={r.icon} glyph={r.glyph} />
                          <button type="button" className="cv-text" aria-expanded={selKey === r.key} title={r.file}>
                            <strong>{r.name}</strong>
                            <span>{r.file}</span>
                          </button>
                        </div>
                      </td>
                      <td className="ct-author" title={r.author}>
                        {r.author}
                      </td>
                      <td className="ct-size">{r.size > 0 ? formatSize(r.size) : ''}</td>
                      <td className="ct-acts" onClick={(e) => e.stopPropagation()}>
                        <div>{r.right}</div>
                      </td>
                    </tr>
                    {selKey === r.key && (
                      <tr className="ct-more">
                        <td colSpan={4}>
                          <div>{r.more}</div>
                        </td>
                      </tr>
                    )}
                  </Fragment>
                ))}
              </tbody>
            ))}
          </table>
        )}
      </div>
    </div>
  );
}
