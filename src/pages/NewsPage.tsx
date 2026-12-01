// 소식 화면: 왼쪽은 공지·패치노트를 날짜순으로 모은 목록(종류로 거르기·찾기), 오른쪽은 바로 읽기.
// 글자는 React가 글자로만 넣어서, 인터넷에서 온 내용에 HTML이 섞여도 실행되지 않는다.
import { useEffect, useRef, useState } from 'react';
import { useApp } from '../app/AppContext';
import { G, Ico } from '../components/Ico';
import { openInstanceManage } from '../lib/playFlow';
import { useInstances } from '../lib/instancesStore';
import { refreshNotices } from '../lib/newsStore';
import { NEWS_KINDS, kindLabel, loadNews, markRead, newsDate, useNewsFeed, type NewsItem, type NewsKind } from '../lib/newsFeed';
import { showToast } from '../lib/toast';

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

// 날짜 묶음: 이번 주 / 이번 달(30일) / 그 전은 연·월
function groupOf(date: string) {
  const t = Date.parse(date);
  if (!Number.isFinite(t)) return '날짜 모름';
  const days = (Date.now() - t) / 86_400_000;
  if (days < 7) return '이번 주';
  if (days < 30) return '최근 한 달';
  const d = new Date(t);
  return `${d.getFullYear()}년 ${d.getMonth() + 1}월`;
}

export default function NewsPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const { items, loading, errors } = useNewsFeed();
  const { list } = useInstances();
  const [kind, setKind] = useState<NewsKind | ''>('');
  const [query, setQuery] = useState('');
  const [sel, setSel] = useState('');
  const reader = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => registerRefresh('news', () => Promise.all([loadNews(true), refreshNotices(false, true)])), [registerRefresh]);

  // 다른 화면이 "이 소식을 보여 줘"를 부탁한다 (홈의 소식 판, 바뀐 점 창 등)
  useEffect(() => {
    const open = (e: Event) => {
      const d = (e as CustomEvent<{ id?: string; kind?: NewsKind }>).detail;
      setQuery('');
      setKind(d.kind ?? '');
      if (d.id) setSel(d.id);
      else if (d.kind) setSel('');
      setTimeout(() => box.current?.querySelector('.on')?.scrollIntoView({ block: 'nearest' }), 0);
    };
    window.addEventListener('mylauncher:news', open);
    return () => window.removeEventListener('mylauncher:news', open);
  }, []);

  const q = query.trim().toLowerCase();
  const shown = items.filter((i) => (!kind || i.kind === kind) && (!q || `${i.title} ${i.label} ${i.body} ${i.notes.join(' ')}`.toLowerCase().includes(q)));
  const cur = shown.find((i) => i.id === sel) ?? shown[0];
  const unread = items.filter((i) => !i.read);

  // 읽기: 화면에 펼쳐 놓은 소식은 읽은 것으로
  const curId = cur?.id;
  useEffect(() => {
    if (active && curId) markRead([curId]);
    reader.current?.scrollTo({ top: 0 });
  }, [active, curId]);

  const openLink = async (i: NewsItem) => {
    const err: string = await window.launcher.openNoticeLink(i.noticeId).catch(() => '링크를 열지 못했어요.');
    if (err) showToast(err, true);
  };
  const server = list.find((i) => i.managed);
  const pack = cur?.instId ? list.find((i) => i.id === cur.instId) : undefined;

  let last = '';
  return (
    <section className="page nw" data-page="news" hidden={!active}>
      <aside className="nw-list">
        <div className="nw-head">
          <div className="nw-title">
            <h1>소식</h1>
            {unread.length > 0 && (
              <button type="button" className="link-button" onClick={() => markRead(unread.map((i) => i.id))}>
                모두 읽음
              </button>
            )}
          </div>
          <label className="search-box">
            <Ico g={G.search} />
            <input type="search" value={query} placeholder="소식에서 찾기" aria-label="소식에서 찾기" onChange={(e) => setQuery(e.target.value)} />
          </label>
          <div className="nw-chips" role="group" aria-label="종류">
            {[{ id: '' as const, label: '전체' }, ...NEWS_KINDS].map((k) => (
              <button key={k.id || 'all'} type="button" className={kind === k.id ? 'on' : ''} aria-pressed={kind === k.id} onClick={() => (setKind(k.id), setSel(''))}>
                {k.label}
              </button>
            ))}
          </div>
          {errors.length > 0 && <p className="versions">{errors.join(' · ')}을(를) 새로 받지 못했어요.</p>}
        </div>
        <div className="nw-scroll" ref={box}>
          {shown.map((i) => {
            const g = groupOf(i.date);
            const head = g !== last ? g : '';
            last = g;
            return (
              <div key={i.id}>
                {head && <h3>{head}</h3>}
                <button type="button" className={`nw-item${i.id === cur?.id ? ' on' : ''}${i.read ? '' : ' new'}`} aria-current={i.id === cur?.id ? 'true' : undefined} onClick={() => setSel(i.id)}>
                  {i.read ? <span></span> : <span className="un" role="img" aria-label="안 읽음"></span>}
                  <span>
                    <strong title={i.title}>{i.title}</strong>
                    <small>{[kindLabel(i.kind), i.label, newsDate(i.date)].filter(Boolean).join(' · ')}</small>
                  </span>
                </button>
              </div>
            );
          })}
          {!shown.length && <p className="versions nw-none">{loading ? '불러오는 중…' : q ? '찾는 소식이 없어요. 다른 말로 찾아보세요.' : kind === 'pack' ? '모드팩을 설치하면 그 모드팩의 바뀐 점이 여기에 모여요.' : '지금은 소식이 없어요.'}</p>}
        </div>
      </aside>
      <div className="nw-read" ref={reader}>
        {cur && (
          <article key={cur.id}>
            {cur.image && <img className="nw-photo" src={cur.image} alt="" draggable={false} />}
            <span className="nw-kind">{kindLabel(cur.kind)}</span>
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
        )}
      </div>
    </section>
  );
}
