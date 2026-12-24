// 마인크래프트 버전 + 모드 로더 + 로더 버전 고르기. 새 인스턴스 창과 관리 화면의 "버전" 탭이 같이 쓴다.
import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { josa } from '../../lib/josa';
import { invoke } from '../../lib/tauri';
import { Dropdown } from '../../components/Dropdown';
import { LOADERS, PLUGIN_LOADERS, hasBuildNumbers, loaderLabel, type Loader, type LoaderVersion, type McVersion } from './types';

export interface VersionChoice {
  mc: string;
  loader: Loader;
  lv: string;
}

// active가 true인 동안 목록을 받는다. initial을 주면 그 값으로 시작한다(같은 버전·로더면 로더 버전도 그대로 둔다).
export function useVersionPicker(active: boolean, initial?: VersionChoice) {
  const [versions, setVersions] = useState<McVersion[]>([]);
  const [snapshots, setSnapshots] = useState(false);
  const [beta, setBeta] = useState(false); // 옛 베타·알파 버전
  const [alpha, setAlpha] = useState(false);
  const [query, setQuery] = useState(''); // 버전 찾기 칸 (목록이 100개가 넘어서)
  const [mc, setMc] = useState(initial?.mc ?? '');
  const [loader, setLoader] = useState<Loader>(initial?.loader ?? 'vanilla');
  const [loaderVersions, setLoaderVersions] = useState<LoaderVersion[]>([]);
  const [lv, setLv] = useState(initial?.lv ?? '');
  const [note, setNote] = useState(''); // 마인크래프트 버전 목록 안내
  const [loaderNote, setLoaderNote] = useState(''); // 모드 로더 버전 목록 안내 (바닐라로 돌아오면 지운다)

  // 마인크래프트 버전 목록
  useEffect(() => {
    if (!active || versions.length) return;
    setNote('버전 목록을 받는 중…');
    invoke<{ ok: boolean; error?: string; versions?: McVersion[]; latest?: { release: string } }>('versions_minecraft')
      .then((r) => {
        if (!r.ok || !r.versions) return setNote(r.error ?? '버전 목록을 받지 못했어요.');
        setVersions(r.versions);
        setMc((cur) => cur || r.latest?.release || r.versions?.[0]?.id || '');
        setNote('');
      })
      .catch((e) => setNote(String(e)));
  }, [active, versions.length]);

  // 마인크래프트 버전이나 로더를 바꾸면 로더 버전 목록을 다시 받는다
  const initMc = initial?.mc;
  const initLoader = initial?.loader;
  const initLv = initial?.lv;
  useEffect(() => {
    if (!active) return; // 창이 닫히는 동안에는 보이던 것을 그대로 둔다 (다시 열면 새로 받는다)
    setLoaderVersions([]);
    setLv('');
    setLoaderNote('');
    if (loader === 'vanilla' || !mc) return;
    let stale = false;
    setLoaderNote(`${loaderLabel(loader)} 버전 목록을 받는 중…`);
    invoke<{ ok: boolean; error?: string; versions?: LoaderVersion[] }>('versions_loader', { loader, mcVersion: mc })
      .then((r) => {
        if (stale) return;
        if (!r.ok || !r.versions) return setLoaderNote(r.error ?? '목록을 받지 못했어요.');
        setLoaderVersions(r.versions);
        const keep = mc === initMc && loader === initLoader ? initLv : undefined; // 처음 값과 같은 조합이면 지금 쓰는 로더 버전을 그대로
        setLv((r.versions.find((v) => v.version === keep) ?? r.versions.find((v) => v.recommended) ?? r.versions[0])?.version ?? '');
        setLoaderNote(r.versions.length ? '' : `마인크래프트 ${mc}에서 쓸 수 있는 ${loaderLabel(loader)} 버전이 없어요.`);
      })
      .catch((e) => !stale && setLoaderNote(String(e)));
    return () => {
      stale = true;
    };
  }, [active, loader, mc, initMc, initLoader, initLv]);

  const allowed = (t: string) => t === 'release' || (snapshots && t === 'snapshot') || (beta && t === 'old_beta') || (alpha && t === 'old_alpha');

  // 목록에서 직접 고른 것은 찾는 글자를 바꾸기 전까지 그대로 둔다 (보일 종류를 켜고 꺼도)
  const byHand = useRef<string | null>(null); // 직접 골랐을 때의 찾는 글자
  const pick = (id: string) => {
    byHand.current = query.trim();
    setMc(id);
  };

  // 버전 찾기: 친 글자와 똑같은 버전이 있으면 그것을 고른다. 그 버전이 꺼 둔 종류라면 고른 것을 비우고 안내한다
  // (다른 버전이 골라진 채 만들어지지 않게). 찾기를 지우면 처음 버전으로 돌아온다.
  // 똑같은 것이 없을 때만 맞는 것 중 첫 번째(가장 새것)를 고르고 (지금 고른 버전이 이미 맞으면 그대로), 맞는 것이 없으면 비운다.
  // 고른 버전이 바뀔 때는 다시 돌지 않는다 (목록에서 직접 고른 것을 되돌리지 않게)
  useEffect(() => {
    const q = query.trim();
    if (!versions.length || byHand.current === q) return;
    byHand.current = null;
    if (!q) return setMc((cur) => cur || initMc || versions.find((v) => v.type === 'release')?.id || '');
    const exact = versions.find((v) => v.id === q);
    if (exact) {
      return setMc(allowed(exact.type) ? exact.id : '');
    }
    const first = versions.find((v) => allowed(v.type) && v.id.includes(q));
    setMc((cur) => (!first ? '' : cur.includes(q) ? cur : first.id));
  }, [query, versions, snapshots, beta, alpha]);

  // 친 글자와 똑같은 버전이 있는데 꺼 둔 종류라 안 보인다
  const hidden = versions.find((v) => v.id === query.trim() && !allowed(v.type));

  // 찾는 글자에 맞는 버전이 하나도 없다 (빈 목록이 고장 난 것처럼 보이지 않게 안내한다)
  const noMatch = query.trim() !== '' && versions.length > 0 && !versions.some((v) => allowed(v.type) && v.id.includes(query.trim()));

  const shown = useMemo(() => {
    const q = query.trim();
    return versions.filter((v) => v.id === mc || (allowed(v.type) && (!q || v.id.includes(q))));
  }, [versions, snapshots, beta, alpha, mc, query]);

  // 새 창을 열 때처럼 처음 상태로 (받아 둔 버전 목록은 다시 쓴다)
  const reset = () => {
    byHand.current = null;
    setQuery('');
    setSnapshots(false);
    setBeta(false);
    setAlpha(false);
    setLoader('vanilla');
    setMc(versions.find((v) => v.type === 'release')?.id ?? '');
  };

  const complete = mc !== '' && (loader === 'vanilla' || lv !== '');
  // 고르지 못한 이유 한 줄 (받는 중 안내가 있으면 그것을 먼저)
  const status = note || loaderNote || (mc === '' ? '마인크래프트 버전을 골라 주세요.' : loader !== 'vanilla' && lv === '' ? `${loaderLabel(loader)} 버전을 골라 주세요.` : '');
  return { mc, pick, loader, setLoader, lv, setLv, snapshots, setSnapshots, beta, setBeta, alpha, setAlpha, query, setQuery, shown, loaderVersions, complete, status, note, loaderNote, noMatch, hidden, reset };
}

// 모드 로더 한 줄 설명 (처음 쓰는 사람용)
const LOADER_HINT: Record<string, string> = {
  vanilla: '모드 없이 마인크래프트 그대로 즐겨요. 나중에 로더를 바꿀 수도 있어요.',
  forge: '가장 오래된 모드 로더예요. 옛 버전용 모드가 특히 많아요.',
  neoforge: 'Forge에서 갈라져 나온 새 로더예요. 최신 버전의 새 모드가 많이 나와요.',
  fabric: '가볍고 빨라요. 새 마인크래프트 버전에 빨리 맞춰지고 모드도 많아요.',
  quilt: 'Fabric과 비슷한 로더예요. Fabric 모드를 거의 그대로 쓸 수 있어요.',
};

const TYPE_NAME: Record<string, string> = { snapshot: '스냅샷', old_beta: '베타', old_alpha: '알파' };
const TYPE_NOTE: Record<string, string> = { snapshot: ' (스냅샷)', old_beta: ' (베타)', old_alpha: ' (알파)' };

export type VersionPickerState = ReturnType<typeof useVersionPicker>;

// 모드 로더 타일의 그림: 바닐라는 잔디 블록(직접 그림), 나머지는 Modrinth 앱에 들어 있는 로더 그림(public/images/loaders, 96px로 줄임)
// 플러그인 서버 그림은 각 프로젝트의 공식 로고(Paper·Purpur·Spigot·Folia는 GitHub 프로젝트 그림, Bukkit·CraftBukkit은 Modrinth의 Bukkit 그림)
const LOADER_IMG: Record<string, string> = { forge: 'forge.png', neoforge: 'neoforge.png', fabric: 'fabric.png', quilt: 'quilt.png', paper: 'paper.png', purpur: 'purpur.png', folia: 'folia.png', spigot: 'spigot.png', craftbukkit: 'bukkit.svg' };
const GrassBlock = () => (
  <svg className="loader-ico" viewBox="0 0 26 30" aria-hidden="true">
    <path d="M13 1 25 8 13 15 1 8Z" fill="#79c850" />
    <path d="M1 8 13 15v14L1 22Z" fill="#8b5a34" />
    <path d="M25 8 13 15v14l12-7Z" fill="#6a4226" />
    <path d="M1 8 13 15v4.5L1 12.5Z" fill="#55a233" />
    <path d="M25 8 13 15v4.5l12-6.5Z" fill="#448a29" />
    <path d="M13 4.5 17 6.8 13 9.1 9 6.8Z" fill="#8fdc62" />
    <path d="M4 14l2 1.2v2.2L4 16.2ZM9 20l2 1.2v2.2L9 22.2Z" fill="#5e3a21" />
    <path d="M21 14.6 19 15.8v2.2l2-1.2Z" fill="#563320" />
  </svg>
);

// onlyLv: 마인크래프트 버전·모드 로더 종류는 고정(모드팩)이라 로더 버전만 고르게 한다
// loaders: 고를 수 있는 모드 로더를 줄일 때 (서버 만들기는 지원하는 종류만). 플러그인 서버는 여기에 적었을 때만 보인다(인스턴스에는 안 씀)
export function VersionFields({ p, onlyLv, loaders }: { p: VersionPickerState; onlyLv?: boolean; loaders?: Loader[] }) {
  const uid = useId();
  const mcLabel = `${uid}-mc`;
  const lvLabel = `${uid}-lv`;
  return (
    <>
      {!onlyLv && (
      <>
      <div className="inst-field">
        <span id={mcLabel}>마인크래프트 버전</span>
        {/* 고른 버전(왼쪽)과 목록을 줄이는 찾기 칸(오른쪽, 돋보기)을 한 줄에 둔다. 두 칸이 위아래로 있으면 입력 칸이 두 개처럼 보여 헷갈린다 */}
        <div className="inst-version-row">
          <Dropdown value={p.mc} onChange={p.pick} labelledBy={mcLabel} options={p.shown.map((v) => ({ value: v.id, label: `${v.id}${TYPE_NOTE[v.type] ?? ''}` }))} />
          <label className="search-box inst-version-search">
            <span className="icon" aria-hidden="true">
              {'\uE721'}
            </span>
            <input type="search" value={p.query} placeholder="찾기 (예: 1.20)" aria-label="마인크래프트 버전 찾기" onChange={(e) => p.setQuery(e.target.value)} />
          </label>
        </div>
        {p.hidden ? (
          <p className="versions" role="status">
            {`'${p.hidden.id}' 버전은 아래에서 ${josa(`'${TYPE_NAME[p.hidden.type] ?? '스냅샷'}'`, '을/를')} 켜면 골라져요.`}
          </p>
        ) : (
          p.noMatch && (
            <p className="versions" role="status">
              찾는 버전이 없어요. 글자를 바꾸거나, 아래에서 스냅샷·알파·베타를 켜 보세요.
            </p>
          )
        )}
        <div className="ver-chips" role="group" aria-label="보일 버전 종류">
          {([['스냅샷', p.snapshots, p.setSnapshots], ['알파', p.alpha, p.setAlpha], ['베타', p.beta, p.setBeta]] as const).map(([label, on, set]) => (
            <button key={label} type="button" className={on ? 'on' : ''} aria-pressed={on} onClick={() => set(!on)}>
              {label}
            </button>
          ))}
          <span className="versions">스냅샷은 나오기 전 시험판, 알파·베타는 정식 출시 전의 아주 옛 버전이에요</span>
        </div>
      </div>
      <div className="inst-field inst-span">
        <span>모드 로더</span>
        <div className="loader-tiles" role="group" aria-label="모드 로더">
          {LOADERS.filter((l) => !loaders || loaders.includes(l.id)).map((l) => (
            <button key={l.id} type="button" className={l.id === p.loader ? 'on' : ''} aria-pressed={l.id === p.loader} onClick={() => p.setLoader(l.id)}>
              {LOADER_IMG[l.id] ? <img className="loader-ico" src={`images/loaders/${LOADER_IMG[l.id]}`} alt="" draggable={false} /> : <GrassBlock />}
              {l.label}
            </button>
          ))}
        </div>
      </div>
      {LOADER_HINT[p.loader] && (
        <p className="versions inst-span" id={`${uid}-hint`}>
          {LOADER_HINT[p.loader]}
        </p>
      )}
      {PLUGIN_LOADERS.some((l) => loaders?.includes(l.id)) && (
        <div className="inst-field inst-span">
          <span>플러그인 서버 (모드 없이 접속)</span>
          <div className="loader-tiles" role="group" aria-label="플러그인 서버">
            {PLUGIN_LOADERS.filter((l) => loaders?.includes(l.id)).map((l) => (
              <button key={l.id} type="button" className={l.id === p.loader ? 'on' : ''} aria-pressed={l.id === p.loader} onClick={() => p.setLoader(l.id)}>
                <img className="loader-ico" src={`images/loaders/${LOADER_IMG[l.id]}`} alt="" draggable={false} />
                {l.label}
              </button>
            ))}
          </div>
        </div>
      )}
      </>
      )}
      {/* 바닐라일 때도 자리는 그대로 두고 보이지만 않게 한다 (높이가 들쭉날쭉하지 않게) */}
      <div className="inst-field inst-span" style={p.loader === 'vanilla' ? { visibility: 'hidden' } : undefined} aria-hidden={p.loader === 'vanilla'}>
        <span id={lvLabel}>{p.loader === 'vanilla' ? '모드 로더 버전' : hasBuildNumbers(p.loader) ? `${loaderLabel(p.loader)} 빌드` : `${loaderLabel(p.loader)} 버전`}</span>
        <Dropdown
          value={p.lv}
          onChange={p.setLv}
          labelledBy={lvLabel}
          disabled={p.loader === 'vanilla' || !p.loaderVersions.length}
          options={p.loaderVersions.map((v) => ({ value: v.version, label: `${hasBuildNumbers(p.loader) ? '빌드 ' : ''}${v.version}${v.recommended ? ' (추천)' : ''}` }))}
        />
      </div>
    </>
  );
}
