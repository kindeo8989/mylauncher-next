// 찾기 목록의 부품: 왼쪽 필터 묶음, 위쪽 찾기 줄, 결과 목록(줄/카드). 모드팩 찾기(FindPage)와 인스턴스의 받기(ContentMarket)가 같이 쓴다.
import { useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import NetImg from '../../components/NetImg';
import { Dropdown } from '../../components/Dropdown';
import { G, Ico, ServerIco } from '../../components/Ico';
import { count } from '../instances/types';
import { InstIcon } from '../instances/parts';
import { ProviderIcon } from '../../components/ProviderIcon';
import { EmptyState } from '../../components/EmptyState';
import { sortsFor, categoryLabel, hitTags } from './labels';
import { settleChild } from '../../lib/animOnce';
import { PROVIDER_NAME, keyOf, makerOf, toggleCat, type CatProvider, type Cats, type FindSearch, type Found } from './useFindSearch';

const MAX_TAGS = 3;
const MARK_NAME = { sponsored: 'Sponsored', gem: 'Hidden Gem', popular: 'Popular' };
// 그림 위에 표시 탭을 얹는다
const art = (h: Found) => (
  <span className={`f-art${h.mark ? ' marked' : ''}`}>
    <InstIcon icon={h.icon} name={h.title} />
    {h.mark && <span className="f-mark">{MARK_NAME[h.mark]}</span>}
  </span>
);

// 받은 수를 사이트마다 (두 곳에 다 있으면 두 줄, 많은 쪽이 위)
const sitesOf = (h: Found) => [{ provider: h.provider, downloads: h.downloads ?? 0 }, ...(h.alt ? [h.alt] : [])].sort((a, b) => b.downloads - a.downloads);
const siteTitle = (h: Found) => sitesOf(h).map((s) => `${PROVIDER_NAME[s.provider]} ${count(s.downloads)}`).join(' · ');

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
export function Group({ title, icon, children }: { title: string; icon?: ReactNode; children: ReactNode }) {
  const [open, setOpen] = useState(true);
  return (
    <section className="fs-group">
      <button type="button" className="fs-title" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Ico g={open ? G.chevDown : G.right} />
        {title}
        {icon}
      </button>
      {open && children}
    </section>
  );
}

// 하나만 고르는 묶음 (받을 곳·모드 로더)
export function RadioGroup<T extends string>({ title, name, value, options, onPick }: { title: string; name: string; value: T; options: { id: T; label: string; off?: boolean; icon?: ReactNode }[]; onPick: (id: T) => void }) {
  return (
    <Group title={title}>
      <div role="radiogroup" aria-label={title}>
        {options.map((o) => (
          <label key={o.id} className={`fs-opt${o.off ? ' off' : ''}`} title={o.off ? '지금은 쓸 수 없어요' : undefined}>
            <input type="radio" name={name} checked={value === o.id} disabled={o.off} onChange={() => onPick(o.id)} />
            <span>{o.label}</span>
            {o.icon}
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
          <Group key={p} title={from.length > 1 ? `분류 · ${PROVIDER_NAME[p]}` : '분류'} icon={from.length > 1 ? <ProviderIcon provider={p} size={14} /> : undefined}>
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
  source: string; // 받을 곳(all·modrinth·curseforge): 쓸 수 있는 정렬이 다르다
  lead?: ReactNode; // 맨 앞에 놓을 것 (필터를 숨겼을 때의 뒤로 버튼)
  kindPicker?: ReactNode; // 찾기 칸 왼쪽에 놓을 종류 고르기 (모드팩·모드 …). 인스턴스의 받기(ContentMarket)는 쓰지 않는다
  children?: ReactNode;
}
export function FindBar({ layout, filterCount, query, setQuery, placeholder, sort, setSort, source, lead, kindPicker, children }: BarProps) {
  const { grid, side, setGrid, setSide } = layout;
  const sortId = useId();
  const label = side ? '필터 숨기기' : '필터 보기';
  return (
    <div className="fm-bar">
      {lead}
      <button type="button" className={`fm-sq${side ? ' on' : ''}`} title={label} aria-label={label} aria-pressed={side} onClick={() => setSide(!side)}>
        <Ico g={G.filter} />
        {!side && filterCount > 0 && <small>{filterCount}</small>}
      </button>
      {/* 종류 고르기가 있으면 찾기 칸 안 왼쪽에 같이 넣는다 (칸 하나처럼 보이게) */}
      {(() => {
        const box = (
          <label className="search-box">
            <Ico g={G.search} />
            <input type="search" value={query} placeholder={placeholder} aria-label={placeholder} onChange={(e) => setQuery(e.target.value)} />
          </label>
        );
        return kindPicker ? (
          <div className="fm-find">
            {kindPicker}
            {box}
          </div>
        ) : (
          box
        );
      })()}
      {sort !== null && (
        <>
          <span id={sortId} className="sr-only">
            정렬
          </span>
          <Dropdown value={sort} onChange={setSort} labelledBy={sortId} options={sortsFor(source).map((s) => ({ value: s.value, label: s.label, icon: s.only && source === 'all' ? <ProviderIcon provider={s.only} /> : undefined }))} tall />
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
  authorLink?: (h: Found) => (() => void) | undefined; // 제작자 페이지로 갈 수 있으면 그 동작 (없으면 글자만)
  onVersions: (h: Found) => void;
  onGet: (h: Found) => void;
  onServer?: (h: Found) => void; // 있으면 [버전 고르기] 자리에 [서버 파일 받기]
  get: (h: Found) => RowGet;
  info: (h: Found) => string;
  noneTitle?: string; // 결과가 하나도 없을 때
  onClear?: () => void; // 찾는 말과 필터를 모두 지운다
}
// "by 제작자": 줄·카드 전체가 버튼이라 안에 버튼을 못 넣어 링크 모양 글자로 둔다 (누르면 줄이 열리지 않고 제작자 화면으로)
function ByAuthor({ name, go }: { name: string; go?: () => void }) {
  if (!go) return <small title={`만든 사람: ${name}`}>by {name}</small>;
  const run = (e: { stopPropagation: () => void; preventDefault: () => void }) => (e.stopPropagation(), e.preventDefault(), go());
  return (
    <small className="by-link" role="link" tabIndex={0} title={`${name}의 다른 작품 보기`} onClick={run} onKeyDown={(e) => (e.key === 'Enter' || e.key === ' ') && run(e)}>
      by {name}
    </small>
  );
}
export function FindResults({ find, grid, top, onOpen, authorLink, onVersions, onGet, onServer, get, info, noneTitle, onClear }: ResultsProps) {
  const { hits, note, total, loading, canMore, scroller, end } = find;
  const none = !hits.length && !loading && note !== '' && note === noneTitle;
  const failed = !hits.length && !loading && note !== '' && !none;
  const refreshing = loading && hits.length > 0 && note === '찾는 중…'; // 새로 찾는 동안 이전 목록을 옅게 (뼈대가 번쩍이지 않게)
  return (
    <div className="fm-scroll" ref={scroller}>
      {top}
      <p className="versions fm-count" role="status">
        {none || failed ? '' : note || (total > 0 ? `${count(total)}개 찾음` : '')}
      </p>
      {(none || failed) && (
        <EmptyState role="status" icon={none ? G.search : G.refresh} title={none ? noneTitle : '찾지 못했어요'}>
          <p className="versions">{none ? '다른 말로 찾거나 필터를 풀어 보세요.' : note}</p>
          {none ? (
            onClear && (
              <button type="button" className="outline-button" onClick={onClear}>
                찾는 말과 필터 지우기
              </button>
            )
          ) : (
            <button type="button" className="outline-button" onClick={() => find.search(true)}>
              다시 찾기
            </button>
          )}
        </EmptyState>
      )}
      <ul className={`${grid ? 'fd-grid' : 'fr-list'}${refreshing ? ' refreshing' : ''}`} key={grid ? 'g' : 'r'} onAnimationEnd={settleChild}>
        {hits.map((h, n) => {
          const enter = n < 8 ? 'm-stagger' : 'm-swap'; // 처음 8개만 차례로, 이어 받은 것은 흐림만
          const at = { '--i': n } as CSSProperties;
          const g = get(h);
          const have = (
            <span className="fr-have">
              <Ico g={G.check} />
              {g.label}
            </span>
          );
          if (grid)
            return (
              <li key={keyOf(h)} className={`fd-card ${enter}`} style={at}>
                <button type="button" className="fd-open" onClick={() => onOpen(h)} title={h.description}>
                  <span className="fd-art" aria-hidden="true">
                    {h.icon && <NetImg className="fd-blur" src={h.icon} alt="" loading="lazy" />}
                    {art(h)}
                  </span>
                  <strong>{h.title}</strong>
                  {makerOf(h) && (
                    <span className="fd-by">
                      <ByAuthor name={makerOf(h)!} go={authorLink?.(h)} />
                    </span>
                  )}
                  <span className="fd-desc">{h.description}</span>
                </button>
                <div className="fd-foot">
                  <span className="fd-dl" title={siteTitle(h)}>
                    {sitesOf(h).map((s) => (
                      <span key={s.provider}>
                        <small>{count(s.downloads)}</small>
                        <ProviderIcon provider={s.provider} size={16} />
                      </span>
                    ))}
                  </span>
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
            <li key={keyOf(h)} className={`fr ${enter}${g.busy ? ' busy' : ''}${g.done ? ' done' : ''}`} style={at}>
              {h.icon && <NetImg className="fr-blur" src={h.icon} alt="" loading="lazy" aria-hidden="true" draggable={false} />}
              <button type="button" className="fr-open" onClick={() => onOpen(h)} title={h.description}>
                {art(h)}
                <span className="fr-text">
                  <span className="fr-name">
                    <strong>{h.title}</strong>
                    {makerOf(h) && <ByAuthor name={makerOf(h)!} go={authorLink?.(h)} />}
                  </span>
                  <span className="fr-desc">{h.description}</span>
                  <span className="fr-tags">
                    {tags.slice(0, MAX_TAGS).map((t) => (
                      <span key={t}>{t}</span>
                    ))}
                    {tags.length > MAX_TAGS && <span title={tags.slice(MAX_TAGS).join(', ')}>+{tags.length - MAX_TAGS}</span>}
                  </span>
                </span>
                <span className="fr-info" title={[h.alt ? siteTitle(h) : '', info(h)].filter(Boolean).join('\n')}>
                  {g.done ? (
                    have
                  ) : (
                    sitesOf(h).map((s) => (
                      <span key={s.provider}>
                        <Ico g={G.down} />
                        {count(s.downloads)}
                        <ProviderIcon provider={s.provider} size={18} />
                      </span>
                    ))
                  )}
                </span>
              </button>
              {!g.done && (
                <span className="fr-acts">
                  <button type="button" className="fr-get" disabled={g.disabled} title={g.title} onClick={() => onGet(h)}>
                    <Ico g={G.down} />
                    {g.label}
                  </button>
                  {onServer && h.provider !== 'ftb' ? (
                    <button type="button" className="fr-ver fr-server" title="서버 파일 받기: 가장 새 정식 버전을 내 PC의 서버로 만들어요. 서버 파일을 받고 손님 전용 모드는 빼요." aria-label={`${h.title} 서버 파일 받기`} disabled={g.disabled} onClick={() => onServer(h)}>
                      <ServerIco />
                    </button>
                  ) : (
                    <button type="button" className="fr-ver" title="버전 고르기" aria-label={`${h.title} 버전 고르기`} onClick={() => onVersions(h)}>
                      <Ico g={G.note} />
                    </button>
                  )}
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

// 상세를 열었다 닫으면, 열 때 초점이 있던 곳(누른 줄)으로 돌아온다
export function useReturnFocus(open: boolean) {
  useLayoutEffect(() => {
    if (!open) return;
    const from = document.activeElement as HTMLElement | null;
    return () => {
      requestAnimationFrame(() => {
        if (from?.isConnected && from.checkVisibility() && (document.activeElement === document.body || !document.activeElement)) from.focus({ preventScroll: true });
      });
    };
  }, [open]);
}

// 뒤로(← · Alt+← · 마우스 · Esc · 켜진 메뉴 다시 누르기)를 누르면 page 화면에서 onBack을 먼저 쓴다.
// onBack(fromHistory): fromHistory는 ← · Alt+← · 마우스 뒤로 버튼으로 눌렀다는 뜻. false를 돌려주면 막지 않고 앞 화면으로 돌아가게 둔다.
export function usePageBack(on: boolean, page: string, onBack: (fromHistory: boolean) => void | boolean) {
  const ref = useRef(onBack);
  ref.current = onBack;
  useEffect(() => {
    if (!on) return;
    const handle = (e: Event) => {
      if ((e as CustomEvent<string>).detail !== page) return;
      if (ref.current(Boolean((e as { fromHistory?: boolean }).fromHistory)) === false) return;
      e.preventDefault();
    };
    window.addEventListener('mylauncher:back', handle);
    return () => window.removeEventListener('mylauncher:back', handle);
  }, [on, page]);
}

// 쪽 넘기기 (버전 칸·버전 고르기 창): ‹ 1 2 3 4 … 14 › (처음·끝·지금 쪽 둘레만 보이고 나머지는 …)
export function Pager({ page, pages, onPage }: { page: number; pages: number; onPage: (n: number) => void }) {
  if (pages <= 1) return null;
  const items: (number | 'gap')[] = [];
  for (let n = 0; n < pages; n++) {
    const near = Math.abs(n - page) <= 1 || (page <= 2 && n <= 3) || (page >= pages - 3 && n >= pages - 4);
    if (n !== 0 && n !== pages - 1 && !near) continue;
    const last = items[items.length - 1];
    if (typeof last === 'number' && n - last > 1) items.push('gap');
    items.push(n);
  }
  return (
    <nav className="pager" aria-label="버전 쪽">
      <button type="button" disabled={page === 0} aria-label="앞 쪽" onClick={() => onPage(page - 1)}>
        <Ico g={G.chevLeft} />
      </button>
      {items.map((n, i) =>
        n === 'gap' ? (
          <span key={`gap${i}`} aria-hidden="true">
            …
          </span>
        ) : (
          <button key={n} type="button" className={n === page ? 'on' : ''} aria-current={n === page ? 'page' : undefined} onClick={() => onPage(n)}>
            {n + 1}
          </button>
        ),
      )}
      <button type="button" disabled={page >= pages - 1} aria-label="다음 쪽" onClick={() => onPage(page + 1)}>
        <Ico g={G.chevRight} />
      </button>
    </nav>
  );
}
