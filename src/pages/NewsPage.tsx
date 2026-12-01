// 소식 화면: 큰 대표 사진 + 필터 알약 + 사진 카드 격자. 누르면 같은 자리에 읽기 화면이 열린다. (목업 docs/mockup/news.html)
// 전체 탭에는 RPG·런처·모드팩 소식과 마인크래프트 공식 소식이 날짜순으로 섞인다. 마인크래프트 탭은 공식 소식(누르면 minecraft.net)과
// 자바판 패치노트(런처 안에서 읽기). 글자는 React가 글자로만 넣고, 패치노트 본문은 richText가 허용한 태그만 그린다.
import { useEffect, useRef, useState } from 'react';
import { useApp } from '../app/AppContext';
import BackButton from '../components/BackButton';
import { G, Ico } from '../components/Ico';
import RichText from '../lib/richText';
import { openInstanceManage } from '../lib/playFlow';
import { useInstances } from '../lib/instancesStore';
import { refreshNotices } from '../lib/newsStore';
import { kindLabel, loadNews, markRead, newsDate, relevant, useNewsFeed, type NewsItem, type NewsKind } from '../lib/newsFeed';
import { loadMinecraft, mcOpenLink, mcPatchBody, useMinecraft, type McPatch } from '../lib/minecraftNews';
import { showToast } from '../lib/toast';
import { usePageBack } from './find/list';

type Tab = 'all' | 'rpg' | 'mc' | 'launcher';
const TABS: { id: Tab; label: string }[] = [
  { id: 'all', label: '전체' },
  { id: 'rpg', label: 'RPG 서버' },
  { id: 'mc', label: '마인크래프트' },
  { id: 'launcher', label: '런처' },
];
const TAB_OF: Record<NewsKind, Tab> = { notice: 'rpg', server: 'rpg', launcher: 'launcher', pack: 'launcher' };
const RECENT_DAYS = 45; // 패치노트(RPG·런처)는 이 기간 안의 것만 보인다
const MC_IN_ALL = 3; // 전체 탭에 섞는 마인크래프트 소식 수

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
  onOpen: () => void;
}

// 사진이 있으면 사진 카드, 없으면 글자만 있는 카드
function Card({ c }: { c: CardData }) {
  const [bad, setBad] = useState(false);
  const photo = Boolean(c.image) && !bad;
  return (
    <button type="button" className={`nw-card${photo ? '' : ' plain'}`} onClick={c.onOpen} title={c.ext ? 'minecraft.net에서 열어요' : undefined}>
      {photo && (
        <span className="nw-pic">
          <img src={c.image!} alt="" loading="lazy" referrerPolicy="no-referrer" draggable={false} onError={() => setBad(true)} />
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

// 맨 위 큰 배너: 어느 탭에서나 같은 소식들이 있고 좌우 버튼·점으로 넘긴다 (자동으로 넘어가지 않는다)
function Hero({ slides }: { slides: CardData[] }) {
  const [n, setN] = useState(0);
  const at = Math.min(n, slides.length - 1);
  const c = slides[at];
  const go = (d: number) => setN((at + d + slides.length) % slides.length);
  return (
    <div className="nw-hero" role="group" aria-roledescription="배너" aria-label="주요 소식">
      <button type="button" className="nw-slide" key={c.key} onClick={c.onOpen}>
        <img src={c.image ?? ""} alt="" draggable={false} referrerPolicy="no-referrer" />
        <span>
          <span className="nw-tag">
            {c.tag} · {newsDate(c.date)}
          </span>
          <strong>
            {c.title}
            {c.unread && <span className="un" role="img" aria-label="안 읽음"></span>}
          </strong>
          {c.text && <em>{c.text}</em>}
        </span>
      </button>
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

function McPage({ active, onOpenPatch, query }: { active: boolean; onOpenPatch: (p: McPatch) => void; query: string }) {
  const { data, loading } = useMinecraft(active);
  const [snap, setSnap] = useState(false);
  const [moreNews, setMoreNews] = useState(false);
  const [more, setMore] = useState(false);
  const q = query.trim().toLowerCase();
  const match = (s: string) => !q || s.toLowerCase().includes(q);
  const news = (data?.news ?? []).filter((n) => match(`${n.title} ${n.text}`));
  const patches = (data?.patches ?? []).filter((p) => (snap ? p.type === 'snapshot' : p.type === 'release') && match(`${p.title} ${p.version} ${p.text}`));
  const openNews = async (id: string) => {
    const err = await mcOpenLink(id);
    if (err) showToast(err, true);
  };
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
          <Card key={n.id} c={{ key: n.id, tag: '마인크래프트', date: n.date, title: n.title, text: short(n.text, 100), image: n.image, ext: n.link, onOpen: () => n.link && openNews(n.id) }} />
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
      <BackButton className="nw-back" label="소식" />
      {patch.image && <img className="nw-photo" src={patch.image} alt="" draggable={false} referrerPolicy="no-referrer" />}
      <span className="nw-tag">{patch.type === 'release' ? '정식' : '시험판'}</span>
      <h1>{patch.title}</h1>
      <p className="versions">{[patch.version, newsDate(patch.date)].filter(Boolean).join(' · ')}</p>
      {state?.body ? (
        <div className="nw-body nw-rich">
          <RichText text={state.body} format="html" />
        </div>
      ) : (
        <p className="versions nw-load">{state ? state.error : '불러오는 중…'}</p>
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
  const main = useRef<HTMLDivElement>(null);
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
      setSel(d.id ?? '');
      const kind = d.kind ?? all.find((i) => i.id === d.id)?.kind;
      setTab(kind ? TAB_OF[kind] : 'all');
    };
    window.addEventListener('mylauncher:news', open);
    return () => window.removeEventListener('mylauncher:news', open);
  }, [all]);

  const cur = items.find((i) => i.id === sel);
  const reading = Boolean(cur || mcSel);
  usePageBack(active && reading, 'news', () => (setSel(''), setMcSel(null)));

  // 읽기: 직접 연 소식만 읽은 것으로
  const readKey = cur?.id;
  useEffect(() => {
    if (!active) return;
    if (cur) markRead([cur.id]);
  }, [active, readKey]);
  useEffect(() => {
    main.current?.scrollTo({ top: 0 });
  }, [readKey, mcSel?.id, shownTab]);

  const q = query.trim().toLowerCase();
  const inTab = (i: NewsItem) => shownTab === 'all' || TAB_OF[i.kind] === shownTab;
  const unreadOf = (t: Tab) => items.some((i) => !i.read && (t === 'all' || TAB_OF[i.kind] === t));
  const unread = items.filter((i) => !i.read);

  const openLink = async (i: NewsItem) => {
    const err: string = await window.launcher.openNoticeLink(i.noticeId).catch(() => '링크를 열지 못했어요.');
    if (err) showToast(err, true);
  };
  const openMcLink = async (id: string) => {
    const err = await mcOpenLink(id);
    if (err) showToast(err, true);
  };
  const pack = cur?.instId ? list.find((i) => i.id === cur.instId) : undefined;

  // ---- 카드 만들기 (전체·RPG·런처 탭) ----
  const mine = items.filter(inTab);
  const isPatch = (i: NewsItem) => i.noticeId === undefined && (i.kind === 'server' || i.kind === 'launcher');
  const cards: CardData[] = [];
  const latest = new Set<NewsKind>(); // 전체 탭에는 RPG·런처 패치를 하나씩만 올린다 (나머지는 각 탭에서 버전 순으로)
  for (const i of mine) {
    if (isPatch(i)) {
      if (shownTab !== 'all' || latest.has(i.kind)) continue;
      latest.add(i.kind);
      cards.push({ key: i.id, tag: `${i.kind === 'server' ? 'RPG' : '런처'} ${i.label}`, date: i.date, title: i.title, text: short(i.notes[0] ?? '', 90), unread: !i.read, onOpen: () => setSel(i.id) });
      continue;
    }
    cards.push({ key: i.id, tag: kindLabel(i.kind), date: i.date, title: i.title, text: short(i.body || i.notes[0] || '', 90), image: i.image, unread: !i.read, onOpen: () => setSel(i.id) });
  }
  if (shownTab === 'all' && mc.data?.ok) {
    mc.data.news.slice(0, MC_IN_ALL).forEach((n) => cards.push({ key: `mc:${n.id}`, tag: '마인크래프트', date: n.date, title: n.title, text: short(n.text, 90), image: n.image, ext: n.link, onOpen: () => n.link && openMcLink(n.id) }));
    const p = mc.data.patches.find((x) => x.type === 'release');
    if (p) cards.push({ key: `mp:${p.id}`, tag: '마인크래프트 패치', date: p.date, title: p.title, text: short(p.text, 90), image: p.image, onOpen: () => setMcSel(p) });
  }
  cards.sort((a, b) => b.date.localeCompare(a.date));
  const shown = cards.filter((c) => !q || `${c.title} ${c.text} ${c.tag}`.toLowerCase().includes(q));
  // 맨 위 배너: 탭·찾기와 상관없이 같다. 사진 있는 RPG 공지(서버가 있을 때) 3개 + 마인크래프트 소식 4개
  const slides: CardData[] = [
    ...items.filter((i) => i.kind === 'notice' && i.image).slice(0, 3).map((i): CardData => ({ key: i.id, tag: kindLabel(i.kind), date: i.date, title: i.title, text: short(i.body, 120), image: i.image, unread: !i.read, onOpen: () => setSel(i.id) })),
    ...(mc.data?.ok ? mc.data.news.filter((n) => n.image).slice(0, 4).map((n): CardData => ({ key: `mc:${n.id}`, tag: '마인크래프트', date: n.date, title: n.title, text: short(n.text, 120), image: n.image, ext: n.link, onOpen: () => n.link && openMcLink(n.id) })) : []),
  ];
  const grid = shown;
  const rows = shownTab === 'all' ? [] : mine.filter((i) => isPatch(i) && (!q || `${i.title} ${i.label} ${i.notes.join(' ')}`.toLowerCase().includes(q)));

  return (
    <section className="page nw" data-page="news" hidden={!active}>
      <div className="nw-main" ref={main}>
        {mcSel ? (
          <McReader patch={mcSel} />
        ) : cur ? (
          <article key={cur.id}>
            <BackButton className="nw-back" label="소식" />
            {cur.image && <img className="nw-photo" src={cur.image} alt="" draggable={false} />}
            <span className="nw-tag">{kindLabel(cur.kind)}</span>
            <h1>{cur.title}</h1>
            <p className="versions">{[cur.label, newsDate(cur.date)].filter(Boolean).join(' · ')}</p>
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
            <div className="nw-foot">
              {cur.link && (
                <button type="button" className="outline-button" onClick={() => openLink(cur)}>
                  자세히 보기
                </button>
              )}
              {(cur.kind === 'notice' || cur.kind === 'server') && server && (
                <button type="button" className="outline-button" onClick={() => openInstanceManage(server.id, 'overview')}>
                  RPG 서버 열기
                </button>
              )}
              {pack && (
                <button type="button" className="outline-button" onClick={() => openInstanceManage(pack.id, 'settings:pack')}>
                  이 인스턴스 열기
                </button>
              )}
            </div>
          </article>
        ) : (
          <div className="nw-wrap">
            {slides.length > 0 && <Hero slides={slides} />}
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
              <McPage active={active} query={query} onOpenPatch={setMcSel} />
            ) : (
              <>
                {errors.length > 0 && <p className="versions nw-note">{errors.join(' · ')}을(를) 새로 받지 못했어요.</p>}
                <div className="nw-grid">
                  {grid.map((c) => (
                    <Card key={c.key} c={c} />
                  ))}
                </div>
                {rows.length > 0 && (
                  <>
                    <h2 className="nw-sec">패치노트 <small>버전 순</small></h2>
                    {rows.map((i) => (
                      <button key={i.id} type="button" className="nw-pn" onClick={() => setSel(i.id)}>
                        <b>{i.label}</b>
                        <span className="nw-pt">{i.title}</span>
                        <small>
                          {!i.read && <span className="un" role="img" aria-label="안 읽음"></span>}
                          {newsDate(i.date)}
                        </small>
                      </button>
                    ))}
                  </>
                )}
                {!shown.length && !rows.length && <p className="versions nw-none">{loading ? '불러오는 중…' : q ? '찾는 소식이 없어요. 다른 말로 찾아보세요.' : shownTab === 'launcher' ? '지금은 소식이 없어요.' : '지금은 소식이 없어요.'}</p>}
              </>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
