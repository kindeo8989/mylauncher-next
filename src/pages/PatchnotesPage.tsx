import { useCallback, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { useApp } from '../app/AppContext';
import InstanceTag from '../layout/InstanceTag';
import { patchDate } from '../lib/format';
import { getInstalledModpack, getSettingsMetaForReact, subscribeLauncherInfo } from '../lib/launcherInfo';

// ---- 패치노트 화면 ----
// 모드팩 탭은 모드 저장소의 changelog.json, 런처 탭은 런처 저장소의 릴리스 설명이다 (가져오는 곳은 Rust의 home/patchnotes.rs).
type Kind = 'mods' | 'launcher';
const LABEL: Record<Kind, string> = { mods: '모드팩', launcher: '런처' };
const KINDS: Kind[] = ['mods', 'launcher'];

interface Entry {
  version: string;
  date?: string;
  title?: string;
  notes: string[];
}
interface Result {
  ok: boolean;
  error?: string;
  note?: string;
  entries: Entry[];
}
const FAILED: Result = { ok: false, error: '알 수 없는 문제가 생겼어요.', entries: [] };

// 런처 버전은 0으로 시작하는데 -beta가 안 붙어 있으면 "베타"를 붙여 보여 준다. 버전에 이미 -beta가 있으면 중복해서 붙이지 않는다.
function patchTitle(kind: Kind, version: string) {
  const needsBeta = kind === 'launcher' && version.startsWith('0.') && !version.includes('-');
  return needsBeta ? `런처 베타 ${version}` : `${LABEL[kind]} ${version}`;
}

// 첫 줄에서 제목이 될 앞부분을 고른다 ("잠재능력 옵션이 늘었어요 — 장갑…" → "잠재능력 옵션이 늘었어요").
// "(관리자) " 같은 앞 꼬리표는 뗀다. 깔끔하게 자를 곳이 없거나 너무 길면 null (문장 중간에서 끊긴 제목을 만들지 않으려고).
const HEADLINE_MAX = 34;
function noteHeadline(note: string) {
  const text = note.replace(/^\s*[([][^)\]]{1,12}[)\]]\s*/, '');
  const head = text.split(/ — | - | → |: |, |\. | \(/)[0].trim();
  // "전사"처럼 너무 짧은 앞부분은 제목으로 어색해서(4글자 미만) "모드팩 1.0 업데이트"로 대신한다
  return head.length >= 4 && head.length <= HEADLINE_MAX ? head : null;
}

// 일지 제목: changelog에 적은 제목(title)이 있으면 그대로 쓴다.
// 없으면 첫 줄의 앞부분을 쓰고, 첫 줄로 못 만들면 "모드팩 0.55.1 업데이트".
// withCount: 바뀐 점이 더 있으면 "외 N가지"를 붙인다 (오른쪽 큰 제목만. 왼쪽 목록은 좁아서 잘려 보인다).
function patchHeadline(kind: Kind, entry: Entry, withCount?: boolean) {
  // 제목이 버전 숫자와 같으면("1.0.0-beta") 바로 위의 버전과 같은 말이 두 번 나오므로 제목으로 쓰지 않는다
  if (entry.title && entry.title !== entry.version) return entry.title;
  const head = entry.notes.length > 0 ? noteHeadline(entry.notes[0]) : null;
  if (!head) return `${patchTitle(kind, entry.version)} 업데이트`;
  return withCount && entry.notes.length > 1 ? `${head} 외 ${entry.notes.length - 1}가지` : head;
}

function matches(entry: Entry, query: string) {
  return entry.version.includes(query) || (entry.title || '').toLowerCase().includes(query) || entry.notes.some((note) => note.toLowerCase().includes(query));
}

// 글자 안의 검색어에 형광펜(<mark>)을 칠한다. 인터넷에서 온 글이라 HTML로 해석하지 않고 글자 조각으로만 넣는다 (React가 글자로만 넣는다).
function Highlighted({ text, query }: { text: string; query: string }) {
  if (!query) return <>{text}</>;
  const lower = text.toLowerCase();
  const parts: ReactNode[] = [];
  let from = 0;
  let at = lower.indexOf(query);
  while (at !== -1) {
    if (at > from) parts.push(text.slice(from, at));
    parts.push(<mark key={at}>{text.slice(at, at + query.length)}</mark>);
    from = at + query.length;
    at = lower.indexOf(query, from);
  }
  if (from < text.length) parts.push(text.slice(from));
  return <>{parts}</>;
}

// 처음 불러오는 동안 보이는 빈 뼈대 화면: 실제 화면과 같은 두 판(왼쪽 검색+버전 목록, 오른쪽 내용)을 그대로 쓰고, 안만 빈 회색 칸으로 채운다
function Skeleton({ hidden }: { hidden: boolean }) {
  return (
    <div className="patch-split skeleton patch-skeleton" id="patch-skeleton" aria-hidden="true" hidden={hidden}>
      <div className="patch-side skeleton-side">
        <span className="skeleton-block search"></span>
        {[0, 1, 2, 3, 4, 5].map((i) => (
          <span className="skeleton-block item" key={i}></span>
        ))}
      </div>
      <div className="patch-view skeleton-view">
        <span className="skeleton-line w-30"></span>
        <span className="skeleton-line tall w-60"></span>
        {[90, 75, 85, 60, 80].map((w, i) => (
          <span className={`skeleton-line w-${w}`} key={i}></span>
        ))}
      </div>
    </div>
  );
}

export default function PatchnotesPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const meta = useSyncExternalStore(subscribeLauncherInfo, getSettingsMetaForReact);
  const installed = useSyncExternalStore(subscribeLauncherInfo, getInstalledModpack);

  const [kind, setKindState] = useState<Kind>('mods');
  const [entries, setEntriesState] = useState<Entry[]>([]);
  const [selected, setSelectedState] = useState(0); // 오른쪽에 보여 줄 버전의 순서 번호 (번호가 작을수록 새 버전)
  const [query, setQuery] = useState('');
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [skeleton, setSkeleton] = useState(false);
  const [dir, setDir] = useState<'next' | 'prev' | undefined>(undefined); // 탭을 바꿀 때 내용이 움직이는 방향 (처음에는 없다)
  const [leaving, setLeaving] = useState(false);
  const [splitHidden, setSplitHidden] = useState(true);
  const [placeholder, setPlaceholder] = useState('업데이트에서 찾기');
  // 버전을 골랐을 때만 정한다: 그 버전의 한 쪽이 들어오는 방향 ('next' = 더 새 버전, 오른쪽에서). seq가 바뀌면 새 칸으로 다시 그려서 움직임이 다시 시작된다.
  const [slide, setSlide] = useState<{ dir: 'next' | 'prev'; index: number; seq: number } | null>(null);
  const [glowSeq, setGlowSeq] = useState(0); // 새로 불러온 목록이면 "새로 받을 내용" 금색 점이 한 번 은은하게 빛난다 (motion.css .glow-dots)

  // 비동기 작업 안에서 최신 값을 읽으려고 같이 들고 있는 값
  const latest = useRef({ kind: 'mods' as Kind, entries: [] as Entry[], selected: 0 });
  const request = useRef(0); // 그 사이에 다른 탭을 눌렀으면 옛 결과는 버리는 번호
  const slideSeq = useRef(0);
  const glideNext = useRef(false);
  const focusAfter = useRef<'prev' | 'next' | null>(null);
  const scrollAfter = useRef(false);
  const resetListScroll = useRef(false);
  const split = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const view = useRef<HTMLElement>(null);
  const chips = useRef<(HTMLButtonElement | null)[]>([]);
  const [sliderBox, setSliderBox] = useState<{ width: number; x: number; glide: boolean } | null>(null);

  const setKind = (v: Kind) => {
    latest.current.kind = v;
    setKindState(v);
  };
  const setEntries = (v: Entry[]) => {
    latest.current.entries = v;
    setEntriesState(v);
  };
  const setSelected = useCallback((v: number) => {
    latest.current.selected = v;
    setSelectedState(v);
  }, []);

  // ---- 불러오기 ----
  const draw = useCallback(
    (forKind: Kind, result: Result) => {
      const label = LABEL[forKind];
      const failed = !result.ok;
      const hasEntries = result.entries.length > 0;
      setError(failed && !hasEntries ? `${label} 패치노트를 불러오지 못했어요. ${result.error} 위의 새로고침(F5)으로 다시 해 볼 수 있어요.` : '');
      // 다시 불러와도 보고 있던 버전을 유지한다 (없어졌으면 최신으로)
      const current = latest.current.entries[latest.current.selected];
      setEntries(result.entries);
      const keep = current ? result.entries.findIndex((e) => e.version === current.version) : -1;
      setSelected(keep >= 0 ? keep : 0);
      setSplitHidden(!hasEntries);
      setSkeleton(false);
      if (hasEntries && !current) setGlowSeq((n) => n + 1);
      if (!current) resetListScroll.current = true; // 새로 그린 목록(탭을 바꾼 경우 등)은 맨 위부터 보여 준다
      // 업데이트 개수는 검색칸 안내 글자로 보여 준다. 위의 알림 줄은 문제가 있거나 비어 있을 때만 쓴다.
      setPlaceholder(`${result.entries.length}개 업데이트에서 찾기`);
      let text = '';
      if (failed && hasEntries) text = `${result.error} 마지막으로 저장해 둔 ${label} 패치노트를 보여 줘요.`;
      else if (!failed && !hasEntries) text = result.note || `아직 ${label} 패치노트가 없어요.`;
      setNotice(text);
    },
    [setSelected],
  );

  // fresh=true(새로고침 버튼)면 5분 기억을 무시하고 바로 새로 받는다.
  const load = useCallback(
    async (fresh = false) => {
      const forKind = latest.current.kind;
      const mine = ++request.current;
      // 처음 불러올 때만 "불러오는 중"을 보여 준다 (이미 목록이 있으면 조용히 새로 고친다)
      const first = latest.current.entries.length === 0;
      // "불러오는 중" 글은 띄우지 않는다: 글 한 줄이 생겼다 사라지면 아래 내용이 36px 아래에 있다가 위로 올라오는 것처럼 보였다 (빈 뼈대가 대신 보인다)
      setNotice('');
      setSkeleton(first); // 처음 불러오는 동안 빈 뼈대 화면을 보여 준다
      setError('');
      let result: Result;
      try {
        result = await window.launcher.getPatchNotes(forKind, fresh);
      } catch {
        result = FAILED;
      }
      if (mine !== request.current) return; // 그 사이에 다른 탭을 눌렀으면 옛 결과는 버린다
      draw(forKind, result);
    },
    [draw],
  );

  // 패치노트는 열 때마다 불러온다 (5분 안에는 기억해 둔 것을 쓴다). 제목 줄 새로고침·F5는 기억을 무시한다.
  useEffect(() => {
    if (active) load();
  }, [active, load]);
  useEffect(() => registerRefresh('patchnotes', () => load(true)), [registerRefresh, load]);

  // 인스턴스를 바꾸면 모드팩 탭의 내용도 달라진다: 옛 목록을 버리고, 다음에 열 때 다시 불러온다
  useEffect(() => {
    const reset = () => {
      setEntries([]);
      setSelected(0);
    };
    window.addEventListener('mylauncher:instance-changed', reset);
    return () => window.removeEventListener('mylauncher:instance-changed', reset);
  }, [setSelected]);

  // ---- 탭 ----
  const switchTab = useCallback(
    async (next: Kind) => {
      if (next === latest.current.kind) return;
      const direction = KINDS.indexOf(next) > KINDS.indexOf(latest.current.kind) ? 'next' : 'prev';
      glideNext.current = true;
      setKind(next);
      // 새 탭의 패치노트는 옛 내용이 빠져나가는 동안 미리 받기 시작한다 (빠지고 나서 받기 시작하면 빈 화면이 길어진다)
      const mine = ++request.current;
      const fetching: Promise<Result> = window.launcher.getPatchNotes(next, false).catch(() => FAILED);
      // 보이던 내용은 이동 방향으로 밀려 나가며 사라진 뒤에, 새 내용이 반대쪽에서 들어온다
      flushSync(() => setDir(direction));
      const el = split.current;
      if (el && !el.hidden) {
        flushSync(() => setLeaving(true));
        await Promise.all(el.getAnimations().map((a) => a.finished.catch(() => {})));
        setLeaving(false);
      }
      // 탭을 바꾸면 검색어와 고른 버전을 처음 상태로 되돌린다
      setEntries([]);
      setSelected(0);
      setQuery('');
      setSplitHidden(true);
      // 아직 못 받았으면 빈 뼈대를 둔다 (0.35초 안에 오면 뼈대는 보이지 않는다). "불러오는 중" 글은 띄우지 않는다(글이 생겼다 사라지며 화면이 들썩였다)
      setError('');
      setNotice('');
      setSkeleton(true);
      const result = await fetching;
      if (mine !== request.current) return; // 그 사이에 또 탭을 바꿨다
      draw(next, result);
    },
    [draw, setSelected],
  );

  // 런처 업데이트 후 "바뀐 점" 창의 [전체 보기]가 런처 탭을 연다 (play.ts)
  useEffect(() => {
    const open = (e: Event) => switchTab((e as CustomEvent<Kind>).detail);
    window.addEventListener('mylauncher:patch-tab', open);
    return () => window.removeEventListener('mylauncher:patch-tab', open);
  }, [switchTab]);

  // 고른 탭 밑의 금색 칸을 그 탭 자리로 옮긴다. animate=false면 움직임 없이 바로 놓는다 (화면을 처음 열 때, 창 크기·글꼴이 바뀔 때).
  const position = useCallback((animate: boolean) => {
    const chip = chips.current.find((c) => c?.classList.contains('active'));
    if (!chip || chip.offsetWidth === 0) return; // 화면이 가려져 있으면 크기를 알 수 없다
    setSliderBox({ width: chip.offsetWidth, x: chip.offsetLeft, glide: animate });
  }, []);
  useLayoutEffect(() => {
    position(glideNext.current);
    glideNext.current = false;
  }, [kind, active, position]);
  useEffect(() => {
    const onResize = () => position(false);
    window.addEventListener('resize', onResize);
    document.fonts.ready.then(onResize); // 글꼴이 늦게 불러와져 글자 폭이 바뀌어도 자리를 다시 맞춘다
    return () => window.removeEventListener('resize', onResize);
  }, [position]);

  // ---- 목록과 일지 ----
  const q = query.trim().toLowerCase();
  const shown = entries.map((_, i) => i).filter((i) => !q || matches(entries[i], q));
  const sel = shown.length > 0 && !shown.includes(selected) ? shown[0] : selected;
  // 검색으로 고른 버전이 사라지면 첫 결과로 옮겨 둔다 (검색어를 지워도 그 버전이 그대로 남는다)
  useEffect(() => {
    if (sel !== selected) setSelected(sel);
  }, [sel, selected, setSelected]);

  // 지금 내 버전: 모드팩은 마지막으로 받은 버전, 런처는 실행 중인 런처 버전. 서버 인스턴스는 마지막으로 받은 서버 모드팩 버전, 그 밖의 인스턴스는 모드팩으로 설치한 버전.
  const managed = !meta || meta.info?.managed !== false;
  const mine =
    kind === 'mods' ? (managed ? installed : (meta?.info?.pack?.version ?? null)) : (meta?.info?.launcherVersion?.replace(/^v/i, '') ?? null);
  // 내 버전이 목록에 있을 때만 그보다 새 버전을 "새로 받을 내용"으로 본다 (내 버전을 모르면 아무것도 표시하지 않는다).
  const mineIndex = mine ? entries.findIndex((e) => e.version === mine) : -1;
  const isNew = (i: number) => mineIndex > 0 && i < mineIndex;

  const select = (index: number | undefined, from?: 'prev' | 'next') => {
    if (index === undefined) return;
    if (index !== sel) setSlide({ dir: index < sel ? 'next' : 'prev', index, seq: ++slideSeq.current }); // 번호가 작을수록 새 버전
    setSelected(index);
    scrollAfter.current = true;
    focusAfter.current = from ?? null;
  };

  // 고른 줄이 안 보이면 목록을 부드럽게 굴려서 보이게 한다 (움직임 줄이기를 켰으면 바로). 버튼으로 넘겼으면 같은 버튼에 키보드 초점을 둔다 (연달아 Enter로 넘길 수 있게).
  useEffect(() => {
    if (scrollAfter.current) {
      scrollAfter.current = false;
      const reduce = document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      list.current?.querySelector('.patch-item.active')?.scrollIntoView({ block: 'nearest', behavior: reduce ? 'auto' : 'smooth' });
    }
    if (focusAfter.current) {
      const button = view.current?.querySelectorAll<HTMLButtonElement>('.patch-view-nav button')[focusAfter.current === 'prev' ? 0 : 1];
      focusAfter.current = null;
      if (button && !button.disabled) button.focus();
    }
  });
  useLayoutEffect(() => {
    if (resetListScroll.current && list.current) {
      resetListScroll.current = false;
      list.current.scrollTop = 0;
    }
  });
  useEffect(() => {
    const el = list.current;
    if (!el || glowSeq === 0) return;
    el.classList.remove('glow-dots');
    void el.offsetWidth; // 같은 효과를 처음부터 다시 시작하려고 한 번 읽는다
    el.classList.add('glow-dots');
    const t = window.setTimeout(() => el.classList.remove('glow-dots'), 2600);
    return () => window.clearTimeout(t);
  }, [glowSeq]);

  const entry: Entry | undefined = entries[sel];
  const at = shown.indexOf(sel);
  // 목록에 보이는 버전 안에서만 넘긴다 (검색 중이면 찾은 버전끼리)
  const older = shown[at + 1];
  const newer = shown[at - 1];
  const activeSlide = slide && slide.index === sel ? slide : null;

  const items: ReactNode[] = [];
  let lastDate: string | undefined;
  for (const i of shown) {
    const e = entries[i];
    if (e.date !== lastDate) {
      lastDate = e.date;
      if (e.date) items.push(<div className="patch-group" key={`date-${i}`}>{patchDate(e.date, false)}</div>);
    }
    const isActive = i === sel;
    items.push(
      <button
        className={`patch-item${isActive ? ' active' : ''}`}
        type="button"
        key={e.version}
        aria-current={isActive ? 'true' : undefined}
        title={isNew(i) ? `${patchTitle(kind, e.version)} · 새로 받을 내용` : patchTitle(kind, e.version)}
        onClick={() => select(i)}
      >
        {/* 첫 줄: 버전 + 표시(내 버전 칩, 새로 받을 내용은 금색 점), 둘째 줄: 일지 제목 */}
        <span className="patch-item-top">
          <span className="patch-item-version">{e.version}</span>
          {i === mineIndex && <span className="chip muted">내 버전</span>}
          {isNew(i) && <span className="patch-dot" aria-hidden="true"></span>}
        </span>
        <span className="patch-item-title">{e.title || e.notes.length > 0 ? patchHeadline(kind, e) : '바뀐 내용 없음'}</span>
      </button>,
    );
  }

  return (
    <section className="page patch-page" data-page="patchnotes" hidden={!active}>
      {/* 제목 옆에 모드팩/런처 탭. 개수는 검색칸 안내 글자로 보여 준다 */}
      <div className="patch-top">
        <h1>패치노트</h1>
        {" "}
        <div className="patch-tabs" role="group" aria-label="패치노트 종류">
          {/* 고른 탭을 나타내는 금색 테두리 칸. 탭을 바꾸면 이 칸이 미끄러져 옮겨 간다 */}
          <span
            className={`tab-slider${sliderBox?.glide ? ' glide' : ''}`}
            id="tab-slider"
            aria-hidden="true"
            style={sliderBox ? { width: `${sliderBox.width}px`, transform: `translateX(${sliderBox.x}px)` } : undefined}
          ></span>
          {KINDS.map((k, i) => (
            <button
              className={`tab-chip${kind === k ? ' active' : ''}`}
              type="button"
              key={k}
              data-patch={k}
              aria-pressed={kind === k}
              ref={(el) => {
                chips.current[i] = el;
              }}
              onClick={() => switchTab(k)}
            >
              {LABEL[k]}
            </button>
          ))}
        </div>
      </div>
      {/* 모드팩 탭은 고른 인스턴스의 변경 내역이다: 어느 인스턴스인지 한 줄로 (런처 탭에서는 숨긴다) */}
      <div className="patch-instance" id="patch-instance" hidden={kind !== 'mods'}>
        <InstanceTag />
      </div>
      <p className="versions" id="patch-count" role="status" hidden={!notice}>{notice}</p>
      <p className="error-box" id="patch-error" hidden={!error}>{error}</p>
      <Skeleton hidden={!skeleton} />
      <div className={`patch-split${leaving ? ' leaving' : ''}`} id="patch-split" data-dir={dir} ref={split} hidden={splitHidden}>
        <aside className="patch-side">
          <div className="patch-side-head">
            <label className="search-box patch-search">
              <span className="icon" aria-hidden="true">{""}</span>
              {" "}
              <input type="search" id="patch-search" placeholder={placeholder} aria-label="패치노트에서 찾기" autoComplete="off" value={query} onChange={(e) => setQuery(e.target.value)} />
            </label>
            {" "}
            <p className="versions" id="patch-found" role="status" hidden={!q}>
              {shown.length > 0 ? `"${query.trim()}" 들어간 업데이트 ${shown.length}개` : '찾는 내용이 없어요. 다른 말로 찾아보세요.'}
            </p>
          </div>
          <div className="patch-list" id="patch-list" role="group" aria-label="버전 목록" ref={list}>
            {items}
          </div>
        </aside>
        {/* 오른쪽 일지 한 쪽: 위는 고른 버전의 제목·바뀐 내용(길면 칸 안에서 스크롤), 맨 아래 고정 줄에 이전/다음 버전 버튼.
            버튼 줄은 칸 높이와 상관없이 늘 같은 자리에 있어서, 계속 눌러 넘겨도 마우스를 움직이지 않아도 된다. */}
        <article className="patch-view" id="patch-view" aria-live="polite" ref={view}>
          {shown.length === 0 || !entry ? (
            // 찾는 내용이 없어도 오른쪽 칸은 남기고 빈 안내를 보여 준다 (칸이 사라지면 화면 2/3가 텅 빈다)
            <div className="empty-state">
              <p className="empty-title">찾는 업데이트가 없어요</p>
              <p className="versions">다른 말로 찾아보세요</p>
            </div>
          ) : (
            <>
              <div className="patch-view-main" key={`${sel}:${activeSlide ? activeSlide.seq : 0}`} data-slide={activeSlide?.dir}>
                <div className="patch-view-head">
                  <span>{patchTitle(kind, entry.version)}</span>
                  {sel === 0 && <span className="chip ok">최신</span>}
                  {isNew(sel) && <span className="chip accent">새로 받을 내용</span>}
                  {sel === mineIndex && <span className="chip muted">내 버전</span>}
                  {entry.date && <span className="patch-date">{patchDate(entry.date, true)}</span>}
                </div>
                <h2 className="patch-view-title">
                  <Highlighted text={entry.title || entry.notes.length > 0 ? patchHeadline(kind, entry, true) : patchTitle(kind, entry.version)} query={q} />
                </h2>
                <div className="patch-view-body">
                  {entry.notes.length === 0 ? (
                    <p className="patch-empty">바뀐 내용이 따로 적혀 있지 않아요.</p>
                  ) : (
                    <ul className="patch-notes">
                      {entry.notes.map((note, i) => (
                        // --i: 줄마다 조금씩 늦게 나타나는 순서
                        <li key={i} style={{ '--i': i } as React.CSSProperties}>
                          <Highlighted text={note} query={q} />
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              </div>
              <div className="patch-view-nav">
                <button className="secondary-button" type="button" disabled={older === undefined} onClick={() => select(older, 'prev')}>
                  <span className="icon" aria-hidden="true">{""}</span>
                  {older === undefined ? '이전 버전 없음' : `이전 버전 ${entries[older].version}`}
                </button>
                <button className="secondary-button" type="button" disabled={newer === undefined} onClick={() => select(newer, 'next')}>
                  {newer === undefined ? '다음 버전 없음' : `다음 버전 ${entries[newer].version}`}
                  <span className="icon" aria-hidden="true">{""}</span>
                </button>
              </div>
            </>
          )}
        </article>
      </div>
    </section>
  );
}
