// 찾기 목록의 부품: 왼쪽 필터 묶음, 위쪽 찾기 줄, 결과 목록(줄/카드). 모드팩 찾기(FindPage)와 인스턴스의 받기(ContentMarket)가 같이 쓴다.
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { G, Ico } from '../../components/Ico';
import { count } from '../instances/types';
import { InstIcon } from '../instances/parts';
import { SORTS, categoryLabel, hitTags } from './labels';
import { PROVIDER_NAME, keyOf, toggleCat, type CatProvider, type Cats, type FindSearch, type Found } from './useFindSearch';

const MAX_TAGS = 3;

export const saved = (key: string, fallback: string) => {
  try {
    return localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
};
export const keep = (key: string, value: string) => {
  try {
    localStorage.setItem(key, value);
  } catch {
    // 저장하지 못해도 지금 화면에는 적용된다
  }
};

// 보기(줄/카드)와 필터 펼침: 찾기 화면들이 같은 값을 쓴다
export function useFindLayout() {
  const [grid, setGrid] = useState(() => saved('findView', 'list') === 'grid');
  const [side, setSide] = useState(() => saved('findFilters', 'on') !== 'off');
  return {
    grid,
    side,
    setGrid: (on: boolean) => (setGrid(on), keep('findView', on ? 'grid' : 'list')),
    setSide: (on: boolean) => (setSide(on), keep('findFilters', on ? 'on' : 'off')),
  };
}

// 왼쪽 필터의 한 묶음 (제목을 누르면 접힌다)
export function Group({ title, children }: { title: string; children: ReactNode }) {
  const [open, setOpen] = useState(true);
  return (
    <section className="fs-group">
      <button type="button" className="fs-title" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Ico g={open ? G.chevDown : G.right} />
        {title}
      </button>
      {open && children}
    </section>
  );
}

// 하나만 고르는 묶음 (받을 곳·모드 로더)
export function RadioGroup<T extends string>({ title, name, value, options, onPick }: { title: string; name: string; value: T; options: { id: T; label: string; off?: boolean }[]; onPick: (id: T) => void }) {
  return (
    <Group title={title}>
      <div role="radiogroup" aria-label={title}>
        {options.map((o) => (
          <label key={o.id} className={`fs-opt${o.off ? ' off' : ''}`} title={o.off ? '지금은 쓸 수 없어요' : undefined}>
            <input type="radio" name={name} checked={value === o.id} disabled={o.off} onChange={() => onPick(o.id)} />
            <span>{o.label}</span>
          </label>
        ))}
      </div>
    </Group>
  );
}

// 분류 묶음 (받을 곳마다 하나)
export function CategoryGroups({ from, categories, cats, setCats }: { from: CatProvider[]; categories: Record<CatProvider, { id: string; name: string }[]>; cats: Cats; setCats: (f: (c: Cats) => Cats) => void }) {
  return (
    <>
      {from
        .filter((p) => categories[p].length > 0)
        .map((p) => (
          <Group key={p} title={from.length > 1 ? `분류 · ${PROVIDER_NAME[p]}` : '분류'}>
            {p === 'curseforge' && <p className="versions fs-hint">한 번에 하나만 골라요</p>}
            <div role="group" aria-label={`${PROVIDER_NAME[p]} 분류`}>
              {categories[p].map((c) => (
                <label key={c.id} className="fs-opt">
                  <input type="checkbox" checked={cats[p].includes(c.id)} onChange={() => setCats((x) => toggleCat(x, p, c.id))} />
                  <span>{categoryLabel(c.name)}</span>
                </label>
              ))}
            </div>
          </Group>
        ))}
    </>
  );
}

export function FilterHead({ count: n, onReset }: { count: number; onReset: () => void }) {
  return (
    <div className="fs-head">
      <h2>필터</h2>
      {n > 0 && (
        <button type="button" className="link-button" onClick={onReset}>
          모두 풀기 ({n})
        </button>
      )}
    </div>
  );
}

interface BarProps {
  layout: ReturnType<typeof useFindLayout>;
  filterCount: number;
  query: string;
  setQuery: (q: string) => void;
  placeholder: string;
  sort: string | null; // 정렬이 없는 곳(FTB)은 null
  setSort: (s: string) => void;
  follows: boolean;
  lead?: ReactNode; // 맨 앞에 놓을 것 (필터를 숨겼을 때의 뒤로 버튼)
  children?: ReactNode;
}
export function FindBar({ layout, filterCount, query, setQuery, placeholder, sort, setSort, follows, lead, children }: BarProps) {
  const { grid, side, setGrid, setSide } = layout;
  const label = side ? '필터 숨기기' : '필터 보기';
  return (
    <div className="fm-bar">
      {lead}
      <button type="button" className={`fm-sq${side ? ' on' : ''}`} title={label} aria-label={label} aria-pressed={side} onClick={() => setSide(!side)}>
        <Ico g={G.filter} />
        {!side && filterCount > 0 && <small>{filterCount}</small>}
      </button>
      <label className="search-box">
        <Ico g={G.search} />
        <input type="search" value={query} placeholder={placeholder} aria-label={placeholder} onChange={(e) => setQuery(e.target.value)} />
      </label>
      {sort !== null && (
        <>
          <span id="market-sort" className="sr-only">
            정렬
          </span>
          <Dropdown value={sort} onChange={setSort} labelledBy="market-sort" options={follows ? SORTS : SORTS.filter((x) => x.value !== 'follows')} />
        </>
      )}
      <span className="fm-view" role="group" aria-label="보기">
        <button type="button" className={`fm-sq${grid ? '' : ' on'}`} title="줄로 보기" aria-label="줄로 보기" aria-pressed={!grid} onClick={() => setGrid(false)}>
          <Ico g={''} />
        </button>
        <button type="button" className={`fm-sq${grid ? ' on' : ''}`} title="카드로 보기" aria-label="카드로 보기" aria-pressed={grid} onClick={() => setGrid(true)}>
          <Ico g={''} />
        </button>
      </span>
      {children}
    </div>
  );
}

// 줄의 [설치]/[받기]. done이면 이미 있는 것이라 버튼 대신 글자만 보인다
export interface RowGet {
  label: string;
  title: string;
  disabled: boolean;
  done?: boolean;
  busy?: boolean; // 받는 중이면 마우스를 치워도 보인다
}

interface ResultsProps {
  find: FindSearch;
  grid: boolean;
  top?: ReactNode;
  onOpen: (h: Found) => void;
  onVersions: (h: Found) => void;
  onGet: (h: Found) => void;
  get: (h: Found) => RowGet;
  info: (h: Found) => string;
}
export function FindResults({ find, grid, top, onOpen, onVersions, onGet, get, info }: ResultsProps) {
  const { hits, note, total, loading, canMore, scroller, end } = find;
  return (
    <div className="fm-scroll" ref={scroller}>
      {top}
      <p className="versions fm-count" role="status">
        {note || (total > 0 ? `${count(total)}개 찾음` : '')}
      </p>
      <ul className={grid ? 'fd-grid' : 'fr-list'}>
        {hits.map((h) => {
          const g = get(h);
          const have = (
            <span className="fr-have">
              <Ico g={G.check} />
              {g.label}
            </span>
          );
          if (grid)
            return (
              <li key={keyOf(h)} className="fd-card">
                <button type="button" className="fd-open" onClick={() => onOpen(h)} title={h.description}>
                  <span className="fd-art" aria-hidden="true">
                    {h.icon && <img className="fd-blur" src={h.icon} alt="" loading="lazy" />}
                    <InstIcon icon={h.icon} name={h.title} />
                  </span>
                  <strong>{h.title}</strong>
                  <span className="fd-desc">{h.description}</span>
                </button>
                <div className="fd-foot">
                  <small>
                    {count(h.downloads ?? 0)} · {PROVIDER_NAME[h.provider]}
                  </small>
                  {g.done ? (
                    have
                  ) : (
                    <button type="button" className="outline-button" disabled={g.disabled} title={g.title} onClick={() => onGet(h)}>
                      {g.label}
                    </button>
                  )}
                </div>
              </li>
            );
          const tags = hitTags(h);
          return (
            <li key={keyOf(h)} className={`fr${g.busy ? ' busy' : ''}${g.done ? ' done' : ''}`}>
              {h.icon && <img className="fr-blur" src={h.icon} alt="" loading="lazy" aria-hidden="true" draggable={false} />}
              <button type="button" className="fr-open" onClick={() => onOpen(h)} title={h.description}>
                <InstIcon icon={h.icon} name={h.title} />
                <span className="fr-text">
                  <strong>{h.title}</strong>
                  <span className="fr-desc">{h.description}</span>
                  <span className="fr-tags">
                    {tags.slice(0, MAX_TAGS).map((t) => (
                      <span key={t}>{t}</span>
                    ))}
                    {tags.length > MAX_TAGS && <span title={tags.slice(MAX_TAGS).join(', ')}>+{tags.length - MAX_TAGS}</span>}
                  </span>
                </span>
                <span className="fr-info">
                  {g.done ? (
                    have
                  ) : (
                    <span>
                      <Ico g={G.down} />
                      {count(h.downloads ?? 0)}
                    </span>
                  )}
                  <small>{PROVIDER_NAME[h.provider]}</small>
                  <small>{info(h)}</small>
                </span>
              </button>
              {!g.done && (
                <span className="fr-acts">
                  <button type="button" className="fr-get" disabled={g.disabled} title={g.title} onClick={() => onGet(h)}>
                    <Ico g={G.down} />
                    {g.label}
                  </button>
                  <button type="button" className="fr-ver" title="버전 고르기" aria-label={`${h.title} 버전 고르기`} onClick={() => onVersions(h)}>
                    <Ico g={G.note} />
                  </button>
                </span>
              )}
            </li>
          );
        })}
      </ul>
      <div ref={end} className="fm-end">
        {loading && hits.length > 0 && <span className="versions">더 불러오는 중…</span>}
        {canMore && (
          <button type="button" className="link-button" onClick={() => find.search(false)}>
            더 보기
          </button>
        )}
      </div>
    </div>
  );
}

// 뒤로(← · Alt+← · 마우스)를 누르면 page 화면에서 onBack을 먼저 쓴다
export function usePageBack(on: boolean, page: string, onBack: () => void) {
  const ref = useRef(onBack);
  ref.current = onBack;
  useEffect(() => {
    if (!on) return;
    const handle = (e: Event) => {
      if ((e as CustomEvent<string>).detail !== page) return;
      e.preventDefault();
      ref.current();
    };
    window.addEventListener('mylauncher:back', handle);
    return () => window.removeEventListener('mylauncher:back', handle);
  }, [on, page]);
}
