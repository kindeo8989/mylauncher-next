// 홈 오른쪽의 소식 패널: 첫 소식은 큰 카드, 나머지는 한 줄. 누르면 크게 본다.
// 글자는 React가 글자로만 넣어서, 내용에 HTML이 섞여도 실행되지 않는다.
import { useSyncExternalStore, type KeyboardEvent } from 'react';
import { useApp } from '../app/AppContext';
import { getNews, hasNoticePhoto, NEWS_COLLAPSED_COUNT, NOTICE_LABEL_KIND, noticeDate, openAllNews, openNotice, subscribeNews, type Notice } from '../lib/newsStore';

// 라벨 알약 (공지·업데이트·이벤트·점검)
export const NoticeChip = ({ notice }: { notice: Notice }) => <span className={`chip ${NOTICE_LABEL_KIND[notice.label] || 'muted'}`}>{notice.label}</span>;

// 누르거나 Enter/Space를 누르면 크게 본다.
export const clickable = (notice: Notice) => ({
  role: 'button' as const,
  tabIndex: 0,
  'aria-label': `${notice.title} 크게 보기`,
  onClick: () => openNotice(notice),
  onKeyDown: (event: KeyboardEvent) => {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      openNotice(notice);
    }
  },
});

// 첫 소식: 사진(있으면) + 라벨·날짜 + 제목
function Feature({ notice }: { notice: Notice }) {
  const photo = hasNoticePhoto(notice);
  return (
    <article className={`news-feature${photo ? ' has-photo' : ''}`} {...clickable(notice)}>
      {/* 장식용 사진이라 읽어 줄 글자는 제목이 대신한다. 사진이 카드 전체를 채우고, 글은 그 위(아래쪽 어두운 바탕)에 올라간다 */}
      {photo && <img className="news-photo" alt="" src={notice.imageUrl} />}
      <div className="news-feature-body">
        <div className="notice-meta">
          <NoticeChip notice={notice} />
          <span className="notice-date">{noticeDate(notice.date)}</span>
        </div>
        <h3 title={notice.title}>{notice.title}</h3>
      </div>
    </article>
  );
}

// 나머지 소식: 한 줄 (라벨, 제목, 날짜)
function Row({ notice }: { notice: Notice }) {
  return (
    <article className="news-row" {...clickable(notice)}>
      <NoticeChip notice={notice} />
      <span className="news-row-title" title={notice.title}>{notice.title}</span>
      <span className="notice-date">{noticeDate(notice.date)}</span>
    </article>
  );
}

export default function NewsPanel() {
  const { result } = useSyncExternalStore(subscribeNews, getNews);
  const shown = (result?.notices ?? []).slice(0, NEWS_COLLAPSED_COUNT); // 홈에는 처음 몇 개만 보인다 (큰 카드 1장 + 한 줄 2개)
  const { showPage } = useApp();
  return (
    <aside className="news" aria-label="소식">
      <div className="news-head">
        <h2>소식</h2>
        {" "}
        {/* 소식이 없거나 3개 이하여도 항상 누를 수 있다 (없으면 "소식이 없어요"가 보인다) */}
        {/* 패치노트(모드팩·런처 바뀐 점)도 여기서 연다 (왼쪽 메뉴에서는 뺐다) */}
        <button className="link-button news-patchnotes" type="button" onClick={() => showPage('patchnotes')}>패치노트</button>
        <button className="link-button" id="news-toggle" type="button" onClick={openAllNews}>전체 보기 →</button>
      </div>
      <div className="news-list stagger" id="news-list">
        {!result ? (
          // 처음 불러오는 동안: 큰 카드 1장 + 한 줄 2개 자리에 빈 뼈대를 보여 준다. 글은 화면 읽기 프로그램용으로만 둔다.
          <div className="skeleton news-skeleton" role="status" aria-label="소식을 불러오는 중…">
            <span className="skeleton-block feature"></span>
            <span className="skeleton-block row"></span>
            <span className="skeleton-block row"></span>
          </div>
        ) : shown.length > 0 ? (
          shown.map((notice, i) => (i === 0 ? <Feature key={notice.id} notice={notice} /> : <Row key={notice.id} notice={notice} />))
        ) : (
          <div className="news-empty">{result.ok ? '지금은 소식이 없어요.' : '소식을 가져오지 못했어요.'}</div>
        )}
      </div>
      {/* 공지를 가져오지 못했을 때만 이유를 보여 준다 */}
      <p className="versions" id="notice-status" hidden={!result || result.ok}>
        {result && !result.ok ? (result.fromCache ? `${result.error} 마지막으로 받은 소식을 보여 줘요.` : result.error) : ''}
      </p>
    </aside>
  );
}
