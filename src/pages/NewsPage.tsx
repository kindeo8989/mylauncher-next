// 소식 화면: 큰 배너(사진 있는 소식) + 그 오른쪽에 글 소식(공지·런처·RPG 패치노트) + 필터 알약 + 사진 카드 격자. 누르면 같은 자리에 읽기 화면이 열린다.
// 전체 탭에서는 배너·오른쪽에 있는 소식을 아래에서 되풀이하지 않고, 오른쪽에 못 들어간 글 소식은 맨 아래 목록에 둔다 (나누기 lib/news/newsSplit.ts). 종류 탭과 찾기에는 그 종류가 모두 나온다. 마인크래프트 탭은 공식 소식(누르면 minecraft.net)과
// 자바판 패치노트(런처 안에서 읽기). 글자는 React가 글자로만 넣고, 패치노트 본문은 richText가 허용한 태그만 그린다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import NetImg, { useNetImage } from '../components/NetImg';
import { useApp } from '../app/AppContext';
import BackButton from '../components/BackButton';
import { G, Ico } from '../components/Ico';
import RichText from '../lib/richText';
import { openInstanceManage } from '../lib/play/playFlow';
import { useInstances } from '../lib/instances/instancesStore';
import { refreshNotices } from '../lib/news/newsStore';
import { fullDate, kindLabel, loadNews, markRead, newsDate, relevant, useNewsFeed, type NewsItem, type NewsKind } from '../lib/news/newsFeed';
import { TAB_OF, type NewsTab as Tab } from '../lib/news/newsKind';
import { splitNews } from '../lib/news/newsSplit';
import { loadMinecraft, mcOpenLink, mcPatchBody, useMinecraft, type McNews, type McPatch } from '../lib/news/minecraftNews';
import { josa } from '../lib/josa';
import { showToast } from '../lib/toast';
import { useFadeStack } from '../lib/useFadeStack';
import { useSettled } from '../lib/useSettled';
import { usePageBack } from './find/list';

const TABS: { id: Tab; label: string }[] = [
  { id: 'all', label: '전체' },
  { id: 'notice', label: '공지' },
  { id: 'mc', label: '마인크래프트' },
  { id: 'launcher', label: '런처' },
  { id: 'rpg', label: 'RPG 서버' },
];
const RECENT_DAYS = 45; // 패치노트(RPG·런처)는 이 기간 안의 것만 보인다
const MC_IN_ALL = 5; // 전체 탭의 카드에 두는 마인크래프트 소식 수 (배너에 있는 것은 빼고)
const MC_PATCH_IN_ALL = 3; // 전체 탭에 섞는 마인크래프트 버전 패치노트 수 (정식·시험판 각각)
// 맨 위 배너에 올리는 개수 (사진이 있는 것만)
const HERO_NOTICES = 3;
const HERO_MC = 3;
const HERO_MC_PATCHES = 1; // 정식·시험판 각각
const REST_FIRST = 6; // 오른쪽에 못 들어간 글 소식은 아래 목록에 이만큼 먼저 보인다

// 배너 오른쪽에 두는 글 소식 수: 보통 4개, 좁거나 낮은 창은 3개 (05-news.css의 .nw-top 높이와 같은 조건)
const TIGHT = '(max-width: 1160px), (max-height: 700px)';
const onTight = (fn: () => void) => {
  const m = window.matchMedia(TIGHT);
  m.addEventListener('change', fn);
  return () => m.removeEventListener('change', fn);
};

// "제목: 설명" 줄은 제목을 굵게 나눈다 (콜론이 없거나 앞부분이 너무 길면 그대로)
function Note({ line }: { line: string }) {
  const at = line.indexOf(':');
  if (at > 0 && at <= 40 && line.slice(at + 1).trim())
    return (
      <li>
        <strong>{line.slice(0, at).trim()}</strong>
        {line.slice(at + 1).trim()}
      </li>
    );
  return <li>{line}</li>;
}

const short = (s: string, n: number) => (s.length > n ? `${s.slice(0, n).trim()}…` : s);

// 카드 하나: 사진이 없으면 큰 글자(버전·개수)로 채운다
interface CardData {
  key: string;
  tag: string;
  date: string;
  title: string;
  text: string;
  image?: string | null;
  unread?: boolean;
  ext?: boolean; // minecraft.net에서 열린다
  own?: boolean; // 공지·런처·RPG 소식
  find?: string; // 찾기가 보는 글 (없으면 제목·설명·종류)
  onOpen: () => void;
}

// 사진이 있으면 사진 카드, 없으면 글자만 있는 카드
function Card({ c }: { c: CardData }) {
  const { ok: photo, onError } = useNetImage(c.image);
  return (
    <button type="button" data-news={c.key} className={`nw-card${photo ? '' : ' plain'}`} onClick={c.onOpen} title={c.ext ? 'minecraft.net에서 열어요' : undefined}>
      {photo && (
        <span className="nw-pic">
          <img src={c.image!} alt="" loading="lazy" referrerPolicy="no-referrer" draggable={false} onError={onError} />
        </span>
      )}
      <span className="nw-meta">
        <span className="k">{c.tag}</span>
        {newsDate(c.date)}
        {c.ext && ' ↗'}
        {c.unread && <span className="un" role="img" aria-label="안 읽음"></span>}
      </span>
      <strong>{c.title}</strong>
      {c.text && <span className="nw-desc">{c.text}</span>}
    </button>
  );
}

// 배너 오른쪽의 글 소식 하나
function SideItem({ c }: { c: CardData }) {
  return (
    <button type="button" data-news={c.key} className="nw-txt" title={c.title} onClick={c.onOpen}>
      <span className="nw-meta">
        <span className="k">{c.tag}</span>
        {newsDate(c.date)}
        {c.unread && <span className="un" role="img" aria-label="안 읽음"></span>}
      </span>
      <strong>{c.title}</strong>
      {c.text && <span className="d">{c.text}</span>}
    </button>
  );
}

// 글 한 줄: 종류 탭의 패치노트(버전)와 전체 탭의 지난 글 소식
function TextRow({ c, label }: { c: CardData; label: string }) {
  return (
    <button type="button" data-news={c.key} className="nw-pn" onClick={c.onOpen}>
      <b>{label}</b>
      <span className="nw-pt">{c.title}</span>
      <small>
        {c.unread && <span className="un" role="img" aria-label="안 읽음"></span>}
        {newsDate(c.date)}
      </small>
    </button>
  );
}

// 맨 위 큰 배너: 어느 탭에서나 같은 소식들이 있고 좌우 버튼·점으로 넘긴다 (자동으로 넘어가지 않는다)
function Hero({ slides }: { slides: CardData[] }) {
  const [n, setN] = useState(0);
  const at = Math.min(n, slides.length - 1);
  const c = slides[at];
  const go = (d: number) => setN((at + d + slides.length) % slides.length);
  // 넘길 때 이전 배너를 잠깐 아래에 남기고 새 배너가 위에서 흐려지며 덮는다 (교차 흐림)
  const { layers, done } = useFadeStack(c.key, c);
  const inner = (s: CardData) => (
    <>
      <NetImg src={s.image} fallback={<img src="images/home/6.webp" alt="" draggable={false} />} alt="" draggable={false} referrerPolicy="no-referrer" />
      <span>
        <span className="nw-tag">
          {s.tag} · {newsDate(s.date)}
        </span>
        <strong>
          {s.title}
          {s.unread && <span className="un" role="img" aria-label="안 읽음"></span>}
        </strong>
        {s.text && <em>{s.text}</em>}
      </span>
    </>
  );
  return (
    <div className="nw-hero" role="group" aria-roledescription="배너" aria-label="주요 소식">
      {layers.map((l, i) => {
        const old = i < layers.length - 1; // 아래에 남은 이전 배너: 누를 수 없다
        return (
          <button
            type="button"
            className={`nw-slide${i > 0 ? ' swap' : ''}${old ? ' prev' : ''}`}
            key={l.n}
            data-news={old ? undefined : l.key}
            inert={old}
            onAnimationEnd={(e) => e.target === e.currentTarget && done(l.n)}
            onClick={l.value.onOpen}
          >
            {inner(l.value)}
          </button>
        );
      })}
      {slides.length > 1 && (
        <>
          <button type="button" className="nw-arrow prev" aria-label="이전 소식" onClick={() => go(-1)}>
            <Ico g={G.left} />
          </button>
          <button type="button" className="nw-arrow next" aria-label="다음 소식" onClick={() => go(1)}>
            <Ico g={G.right} />
          </button>
          <span className="nw-dots">
            {slides.map((d, k) => (
              <button key={d.key} type="button" className={k === at ? "on" : ""} aria-label={`${k + 1}번째 소식`} aria-current={k === at} onClick={() => setN(k)}></button>
            ))}
          </span>
        </>
      )}
    </div>
  );
}

function McPage({ active, onOpenPatch, onOpenNews, query }: { active: boolean; onOpenPatch: (p: McPatch) => void; onOpenNews: (n: McNews) => void; query: string }) {
  const { data, loading } = useMinecraft(active);
  const [snap, setSnap] = useState(false);
  const [moreNews, setMoreNews] = useState(false);
  const [more, setMore] = useState(false);
  const q = query.trim().toLowerCase();
  const match = (s: string) => !q || s.toLowerCase().includes(q);
  const news = (data?.news ?? []).filter((n) => match(`${n.title} ${n.text}`));
  const patches = (data?.patches ?? []).filter((p) => (snap ? p.type === 'snapshot' : p.type === 'release') && match(`${p.title} ${p.version} ${p.text}`));
  if (!data) return <p className="versions nw-none">{loading ? '불러오는 중…' : '마인크래프트 소식을 불러오지 못했어요.'}</p>;
  if (!data.ok) return <p className="versions nw-none">{data.error || '마인크래프트 소식을 불러오지 못했어요.'} 인터넷 연결을 확인하고 새로고침(F5)해 보세요.</p>;
  return (
    <>
      {data.fromCache && <p className="versions nw-note">인터넷에 연결하지 못해 저장해 둔 소식을 보여요.</p>}
      <h2 className="nw-sec">
        마인크래프트 소식 <small>영어 원문 · minecraft.net</small>
      </h2>
      <div className="nw-grid">
        {(moreNews ? news : news.slice(0, 6)).map((n) => (
          <Card key={n.id} c={{ key: n.id, tag: '마인크래프트', date: n.date, title: n.title, text: short(n.text, 100), image: n.image, onOpen: () => onOpenNews(n) }} />
        ))}
      </div>
      {news.length > 6 && (
        <button type="button" className="link-button nw-more" onClick={() => setMoreNews(!moreNews)}>
          {moreNews ? '접기' : `소식 ${news.length - 6}개 더 보기`}
        </button>
      )}
      {!news.length && <p className="versions">{q ? '찾는 소식이 없어요.' : '자바판 소식이 지금은 없어요.'}</p>}
      <h2 className="nw-sec">
        버전별 패치노트
        <span className="nw-seg" role="group" aria-label="종류">
          <button type="button" className={!snap ? 'on' : ''} aria-pressed={!snap} onClick={() => (setSnap(false), setMore(false))}>
            정식
          </button>
          <button type="button" className={snap ? 'on' : ''} aria-pressed={snap} onClick={() => (setSnap(true), setMore(false))}>
            시험판
          </button>
        </span>
      </h2>
      {(more ? patches : patches.slice(0, 10)).map((p) => (
        <button key={p.id} type="button" className="nw-pn" onClick={() => onOpenPatch(p)}>
          <b>{p.version}</b>
          <span className="nw-pt">{short(p.text, 110) || p.title}</span>
          <small>{newsDate(p.date)}</small>
        </button>
      ))}
      {patches.length > 10 && !more && (
        <button type="button" className="link-button nw-more" onClick={() => setMore(true)}>
          {patches.length - 10}개 더 보기
        </button>
      )}
      {!patches.length && <p className="versions">{q ? '찾는 패치노트가 없어요.' : '패치노트가 없어요.'}</p>}
    </>
  );
}

// 패치노트 읽기 (본문은 눌렀을 때 받는다)
function McReader({ patch }: { patch: McPatch }) {
  const [state, setState] = useState<{ body?: string; error?: string } | null>(null);
  useEffect(() => {
    let alive = true;
    setState(null);
    mcPatchBody(patch.id).then((r) => alive && setState(r.ok ? { body: r.body } : { error: r.error || '본문을 불러오지 못했어요.' }));
    return () => {
      alive = false;
    };
  }, [patch.id]);
  return (
    <article key={patch.id}>
      <BackButton className="back-sq nw-back" />
      {patch.image && <NetImg className="nw-photo" src={patch.image} alt="" draggable={false} referrerPolicy="no-referrer" />}
      <div className="nw-panel nw-head">
        <span className="nw-tag">{patch.type === 'release' ? '정식' : '시험판'}</span>
        <h1>{patch.title}</h1>
        <p className="versions">{[patch.version, fullDate(patch.date)].filter(Boolean).join(' · ')}</p>
      </div>
      {state?.body ? (
        <div className="nw-panel nw-body nw-rich">
          <RichText text={state.body} format="html" />
        </div>
      ) : (
        <div className="nw-panel">
          <p className="versions nw-load">{state ? state.error : '불러오는 중…'}</p>
        </div>
      )}
    </article>
  );
}

// 마인크래프트 소식 읽기: 앱 안에서 사진·제목·요약을 보여 주고, 전체 기사는 버튼으로 minecraft.net에서 연다
function McNewsReader({ news, onOpenLink }: { news: McNews; onOpenLink: () => void }) {
  return (
    <article key={news.id}>
      <BackButton className="back-sq nw-back" />
      {news.image && <NetImg className="nw-photo contain" src={news.image} alt="" draggable={false} referrerPolicy="no-referrer" />}
      <div className="nw-panel nw-head">
        <span className="nw-tag">마인크래프트 소식</span>
        <h1>{news.title}</h1>
        <p className="versions">{fullDate(news.date)} · 영어 원문 · minecraft.net</p>
      </div>
      {news.text && (
        <div className="nw-panel">
          <p className="nw-body">{news.text}</p>
        </div>
      )}
      {news.link && (
        <div className="nw-foot nw-foot-center">
          <button type="button" className="outline-button" onClick={onOpenLink}>
            전체 기사 읽기 ↗
          </button>
        </div>
      )}
    </article>
  );
}

export default function NewsPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const { items: all, loading, errors } = useNewsFeed();
  const { list } = useInstances();
  const server = list.find((i) => i.managed);
  // 모드팩 변경 내역과 오래된 패치노트는 소식에 보이지 않는다 (모드팩은 인스턴스 화면의 모드팩 칸에서 본다)
  const recent = Date.now() - RECENT_DAYS * 86_400_000;
  const items = relevant(all, Boolean(server)).filter((i) => i.kind !== 'pack' && (i.kind === 'notice' || Date.parse(i.date) >= recent));
  const [tab, setTab] = useState<Tab>('all');
  const [find, setFind] = useState(false);
  const [query, setQuery] = useState('');
  const [sel, setSel] = useState('');
  const [mcSel, setMcSel] = useState<McPatch | null>(null);
  const [mcNews, setMcNews] = useState<McNews | null>(null);
  const main = useRef<HTMLDivElement>(null);
  const tight = useSyncExternalStore(onTight, () => window.matchMedia(TIGHT).matches);
  const [moreRest, setMoreRest] = useState(false);
  const rest = useRef<HTMLHeadingElement>(null); // 아래 글 소식 목록의 제목 ([더 보기]가 여기로 간다)
  const [jump, setJump] = useState(0);
  const opened = useRef(''); // 목록에서 누른 소식: 읽고 돌아오면 초점이 그 자리로
  const fromOutside = useRef(false); // 다른 화면(개요·홈)에서 이 소식을 바로 열었다: 뒤로 가면 소식 목록이 아니라 그 화면으로 돌아간다
  const shownTab: Tab = tab === 'rpg' && !server ? 'all' : tab;
  const mc = useMinecraft(active); // 배너에도 마인크래프트 소식이 들어간다

  useEffect(() => registerRefresh('news', () => Promise.all([loadNews(true), refreshNotices(false, true), loadMinecraft(true)])), [registerRefresh]);

  // 다른 화면이 "이 소식을 보여 줘"를 부탁한다 (홈의 소식 판, 바뀐 점 창 등)
  useEffect(() => {
    const open = (e: Event) => {
      const d = (e as CustomEvent<{ id?: string; kind?: NewsKind }>).detail;
      setQuery('');
      setFind(false);
      setMcSel(null);
      setMcNews(null);
      setSel(d.id ?? '');
      fromOutside.current = Boolean(d.id);
      const kind = d.kind ?? all.find((i) => i.id === d.id)?.kind;
      setTab(kind ? TAB_OF[kind] : 'all');
    };
    window.addEventListener('mylauncher:news', open);
    return () => window.removeEventListener('mylauncher:news', open);
  }, [all]);

  // 다른 화면으로 갔다 오면 소식은 다시 "전체"에서 시작한다 (열 때 종류를 정해 주면 그 종류로 열린다)
  useEffect(() => {
    if (active) return;
    setTab('all');
    setFind(false);
    setQuery('');
    setMoreRest(false);
  }, [active]);

  const cur = items.find((i) => i.id === sel);
  const reading = Boolean(cur || mcSel || mcNews);
  usePageBack(active && reading, 'news', (fromHistory) => {
    const leave = fromOutside.current && fromHistory && !mcSel && !mcNews;
    fromOutside.current = false;
    setSel('');
    setMcSel(null);
    setMcNews(null);
    return leave ? false : undefined;
  });
  // 같은 종류의 앞뒤 소식 (목록은 새것부터라서 뒤가 더 이전 버전)
  const sibs = cur ? items.filter((i) => i.kind === cur.kind && (i.noticeId === undefined) === (cur.noticeId === undefined)) : [];
  const at = cur ? sibs.findIndex((i) => i.id === cur.id) : -1;
  const older = at >= 0 ? sibs[at + 1] : undefined;
  const newer = at > 0 ? sibs[at - 1] : undefined;

  // 읽기: 직접 연 소식만 읽은 것으로
  const readKey = cur?.id;
  useEffect(() => {
    if (!active) return;
    if (cur) markRead([cur.id]);
  }, [active, readKey]);
  useEffect(() => {
    main.current?.scrollTo({ top: 0 });
  }, [readKey, mcSel?.id, mcNews?.id, shownTab]);
  useEffect(() => {
    if (reading || !opened.current) return;
    const key = opened.current;
    opened.current = '';
    [...(main.current?.querySelectorAll<HTMLElement>('[data-news]') ?? [])].find((e) => e.dataset.news === key)?.focus();
  }, [reading]);
  useEffect(() => {
    if (!jump) return;
    rest.current?.scrollIntoView({ block: 'start' });
    rest.current?.focus({ preventScroll: true });
  }, [jump]);

  const q = query.trim().toLowerCase();
  const inTab = (i: NewsItem) => shownTab === 'all' || TAB_OF[i.kind] === shownTab;
  const unreadOf = (t: Tab) => items.some((i) => !i.read && (t === 'all' || TAB_OF[i.kind] === t));
  const unread = items.filter((i) => !i.read);

  const openLink = async (i: NewsItem, confirmed = false) => {
    const r = await window.launcher.openNoticeLink(i.noticeId, confirmed).catch(() => null);
    if (r?.needConfirm) return showToast(`${r.host} 사이트를 브라우저로 열어요.`, false, { label: '열기', run: () => void openLink(i, true) });
    if (!r?.ok) showToast(r?.error ?? '링크를 열지 못했어요.', true);
  };
  const openMcLink = async (id: string) => {
    const err = await mcOpenLink(id);
    if (err) showToast(err, true);
  };
  const pack = cur?.instId ? list.find((i) => i.id === cur.instId) : undefined;

  // ---- 카드 만들기 (전체·공지·RPG·런처 탭) ----
  const mine = items.filter(inTab);
  const isPatch = (i: NewsItem) => i.noticeId === undefined && (i.kind === 'server' || i.kind === 'launcher');
  const open = (key: string, run: () => void) => () => {
    opened.current = key;
    run();
  };
  const ownCard = (i: NewsItem): CardData => ({
    key: i.id,
    tag: isPatch(i) ? `${i.kind === 'server' ? 'RPG' : '런처'} ${i.label}` : kindLabel(i.kind),
    date: i.date,
    title: i.title,
    text: short(i.body || i.notes[0] || '', 90),
    image: isPatch(i) ? undefined : i.image,
    unread: !i.read,
    own: true,
    find: `${i.title} ${i.label} ${kindLabel(i.kind)} ${i.body} ${i.notes.join(' ')}`,
    onOpen: open(i.id, () => setSel(i.id)),
  });
  const ownCards = items.map(ownCard); // 탭과 상관없이 모두 (배너와 그 오른쪽이 쓴다)
  const mcCards: CardData[] = [];
  const slides: CardData[] = items.filter((i) => i.kind === 'notice' && i.image).slice(0, HERO_NOTICES).map((i) => ({ ...ownCard(i), text: short(i.body, 120) }));
  if (mc.data?.ok) {
    const newsCard = (n: McNews, len: number): CardData => ({ key: `mc:${n.id}`, tag: '마인크래프트', date: n.date, title: n.title, text: short(n.text, len), image: n.image, onOpen: open(`mc:${n.id}`, () => setMcNews(n)) });
    slides.push(...mc.data.news.filter((n) => n.image).slice(0, HERO_MC).map((n) => newsCard(n, 120)));
    mcCards.push(...mc.data.news.slice(0, MC_IN_ALL + HERO_MC).map((n) => newsCard(n, 90)));
    // 마인크래프트 버전 패치노트: 정식과 시험판(스냅샷)을 각각 MC_PATCH_IN_ALL개까지
    for (const type of ['release', 'snapshot'] as const) {
      const patchCard = (p: McPatch, len: number): CardData => ({ key: `mp:${p.id}`, tag: `마인크래프트 ${type === 'release' ? '패치' : '시험판'} ${p.version}`.trim(), date: p.date, title: p.title, text: short(p.text, len), image: p.image, onOpen: open(`mp:${p.id}`, () => setMcSel(p)) });
      const patches = mc.data.patches.filter((x) => x.type === type);
      slides.push(...patches.filter((p) => p.image).slice(0, HERO_MC_PATCHES).map((p) => patchCard(p, 120)));
      mcCards.push(...patches.slice(0, MC_PATCH_IN_ALL).map((p) => patchCard(p, 90)));
    }
  }
  const byDate = (a: CardData, b: CardData) => b.date.localeCompare(a.date);
  slides.sort(byDate); // 배너도 새 소식부터
  // 배너와 그 오른쪽은 탭·찾기와 상관없이 같다. 마인크래프트 소식을 받는 중이면 빈 배너로 자리만 잡아 둔다
  const waiting = !slides.length && !mc.data;
  useSettled(main, active && !loading && Boolean(mc.data)); // 카드는 처음 들어왔을 때만 떠오른다 (다시 오거나 글을 읽고 돌아오면 바로)
  const place = splitNews(slides, [...ownCards, ...mcCards].sort(byDate), tight ? 3 : 4);
  const hero = slides.length ? place.hero : place.hero.map((c) => ({ ...c, image: c.tag.startsWith('RPG') ? 'images/home/2.webp' : 'images/home/3.webp' }));
  const plain = shownTab === 'all' && !q; // 전체 탭의 기본 모양: 배너·오른쪽에 있는 것은 되풀이하지 않는다
  const hit = (c: CardData) => !q || (c.find ?? `${c.title} ${c.text} ${c.tag}`).toLowerCase().includes(q);
  const patchIds = new Set(mine.filter(isPatch).map((i) => i.id));
  const inThisTab = new Set(mine.map((i) => i.id));
  const grid = plain ? place.grid : [...ownCards.filter((c) => inThisTab.has(c.key) && (shownTab === 'all' || !patchIds.has(c.key))), ...(shownTab === 'all' ? mcCards : [])].filter(hit).sort(byDate);
  const rows = shownTab === 'all' ? [] : mine.filter((i) => patchIds.has(i.id)).map((i) => ({ label: i.label, c: ownCard(i) })).filter((r) => hit(r.c));
  const restRows = plain ? place.rest : [];
  const mcFailed = plain && Boolean(mc.data) && !mc.data!.ok;
  const sideName = server ? '공지와 패치노트' : '공지와 런처 소식';
  const showRest = () => {
    setTab('all');
    setFind(false);
    setQuery('');
    setJump((n) => n + 1);
  };

  return (
    <section className="page nw" data-page="news" hidden={!active}>
      <div className="nw-main" ref={main}>
        {mcNews ? (
          <McNewsReader news={mcNews} onOpenLink={() => openMcLink(mcNews.id)} />
        ) : mcSel ? (
          <McReader patch={mcSel} />
        ) : cur ? (
          <article key={cur.id} className="m-rise">
            <BackButton className="back-sq nw-back" />
            {cur.image && <NetImg className="nw-photo" src={cur.image} alt="" draggable={false} />}
            <div className="nw-panel nw-head">
              <span className="nw-tag">{kindLabel(cur.kind)}</span>
              <h1>{cur.title}</h1>
              <p className="versions">{[cur.label, fullDate(cur.date)].filter(Boolean).join(' · ')}</p>
            </div>
            <div className="nw-panel">
              {cur.noticeId !== undefined ? (
                <p className="nw-body">{cur.body}</p>
              ) : cur.notes.length ? (
                <ul className="nw-body">
                  {cur.notes.map((n, i) => (
                    <Note key={i} line={n} />
                  ))}
                </ul>
              ) : (
                <p className="nw-body">바뀐 내용이 따로 적혀 있지 않아요.</p>
              )}
            </div>
            {(older || newer) && (
              <nav className="nw-step" aria-label="앞뒤 소식">
                <button type="button" className="outline-button" disabled={!older} onClick={() => older && setSel(older.id)}>
                  <Ico g={G.left} />
                  <span>
                    이전 {cur.noticeId === undefined ? '버전' : '소식'}
                    {older && <small>{older.label || older.title}</small>}
                  </span>
                </button>
                <button type="button" className="outline-button" disabled={!newer} onClick={() => newer && setSel(newer.id)}>
                  <span>
                    다음 {cur.noticeId === undefined ? '버전' : '소식'}
                    {newer && <small>{newer.label || newer.title}</small>}
                  </span>
                  <Ico g={G.right} />
                </button>
              </nav>
            )}
            <div className="nw-foot">
              {cur.link && (
                <button type="button" className="outline-button" onClick={() => openLink(cur)}>
                  자세히 보기
                </button>
              )}
              {cur.kind === 'server' && server && (
                <button type="button" className="outline-button" onClick={() => openInstanceManage(server.id, 'overview')}>
                  RPG 서버 열기
                </button>
              )}
              {pack && (
                <button type="button" className="outline-button" onClick={() => openInstanceManage(pack.id, 'changes')}>
                  이 인스턴스 열기
                </button>
              )}
            </div>
          </article>
        ) : (
          <div className="nw-wrap">
            {(waiting || hero.length > 0) && (
              <div className={`nw-top${place.side.length || loading ? '' : ' alone'}`}>
                {waiting ? <div className="nw-hero" aria-hidden="true"></div> : <Hero slides={hero} />}
                {(place.side.length > 0 || loading) && (
                  <aside aria-label={sideName}>
                    <div className="nw-side-head">
                      <h2>{sideName}</h2>
                      {place.rest.length > 0 && (
                        <button type="button" className="link-button" onClick={showRest}>
                          더 보기 ({place.rest.length}개)
                        </button>
                      )}
                    </div>
                    {place.side.map((c) => (
                      <SideItem key={c.key} c={c} />
                    ))}
                    {!place.side.length && <p className="versions">불러오는 중…</p>}
                  </aside>
                )}
              </div>
            )}
            <div className="nw-bar" role="tablist" aria-label="종류">
              {TABS.filter((t) => t.id !== 'rpg' || server).map((t) => (
                <button key={t.id} type="button" role="tab" aria-selected={shownTab === t.id} className={shownTab === t.id ? 'on' : ''} onClick={() => setTab(t.id)}>
                  {t.label}
                  {t.id !== 'mc' && unreadOf(t.id) && <span className="un" role="img" aria-label="안 읽음"></span>}
                </button>
              ))}
              <span className="nw-tools">
                {unread.length > 0 && shownTab !== 'mc' && (
                  <button type="button" className="link-button" onClick={() => markRead(unread.map((i) => i.id))}>
                    모두 읽음
                  </button>
                )}
                {find ? (
                  <label className="search-box">
                    <Ico g={G.search} />
                    <input type="search" autoFocus value={query} placeholder="소식에서 찾기" aria-label="소식에서 찾기" onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && (e.stopPropagation(), setFind(false), setQuery(''))} />
                  </label>
                ) : (
                  <button type="button" className="nw-ico" aria-label="소식에서 찾기" title="찾기" onClick={() => setFind(true)}>
                    <Ico g={G.search} />
                  </button>
                )}
              </span>
            </div>
            {shownTab === 'mc' ? (
              <McPage active={active} query={query} onOpenPatch={setMcSel} onOpenNews={setMcNews} />
            ) : (
              <>
                {errors.length > 0 && <p className="versions nw-note">{josa(errors.join(' · '), '을/를')} 새로 받지 못했어요.</p>}
                <div className="nw-grid">
                  {grid.map((c) => (
                    <Card key={c.key} c={c} />
                  ))}
                </div>
                {rows.length > 0 && (
                  <>
                    <h2 className="nw-sec">패치노트 <small>버전 순</small></h2>
                    {rows.map((r) => (
                      <TextRow key={r.c.key} c={r.c} label={r.label} />
                    ))}
                  </>
                )}
                {mcFailed && <p className="versions">마인크래프트 소식을 불러오지 못했어요. 인터넷 연결을 확인하고 새로고침(F5)해 보세요.</p>}
                {restRows.length > 0 && (
                  <>
                    <h2 className="nw-sec" ref={rest} tabIndex={-1}>
                      지난 {sideName}
                    </h2>
                    {(moreRest ? restRows : restRows.slice(0, REST_FIRST)).map((c) => (
                      <TextRow key={c.key} c={c} label={c.tag} />
                    ))}
                    {restRows.length > REST_FIRST && !moreRest && (
                      <button type="button" className="link-button nw-more" onClick={() => setMoreRest(true)}>
                        {restRows.length - REST_FIRST}개 더 보기
                      </button>
                    )}
                  </>
                )}
                {!grid.length && !rows.length && !restRows.length && !mcFailed && (!plain || !hero.length) && <p className="versions nw-none">{loading || (plain && waiting) ? '불러오는 중…' : q ? '찾는 소식이 없어요. 다른 말로 찾아보세요.' : '지금은 소식이 없어요.'}</p>}
              </>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
