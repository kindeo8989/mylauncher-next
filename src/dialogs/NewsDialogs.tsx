// 공지 크게보기 창과 전체 소식 창. 열기 요청은 lib/newsStore.ts의 openNotice·openAllNews가 한다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { clickable, NoticeChip } from '../components/NewsPanel';
import { getNews, hasNoticePhoto, NOTICE_LABEL_KIND, noticeDate, subscribeNews, type Notice } from '../lib/newsStore';
import { closeDialog } from '../lib/ui';

// 업데이트 소식의 한 줄("제목: 설명")을 목록 항목으로 만든다. 제목은 굵게 윗줄에, 설명은 그 아래에 둔다.
// 콜론이 없거나 앞부분이 너무 길면 제목이 아닌 것으로 보고 한 줄 그대로 보여 준다.
function UpdateNoteItem({ line }: { line: string }) {
  const colon = line.indexOf(':');
  if (colon > 0 && colon <= 40 && line.slice(colon + 1).trim()) {
    return (
      <li>
        <strong className="note-title">{line.slice(0, colon).trim()}</strong>
        <span className="note-desc">{line.slice(colon + 1).trim()}</span>
      </li>
    );
  }
  return (
    <li>
      <span className="note-desc">{line}</span>
    </li>
  );
}

// 공지 크게보기: 사진(있으면)과 제목, 라벨, 날짜, 전체 내용을 큰 창으로 보여 준다.
function NoticeDialog() {
  const { notice, noticeSeq } = useSyncExternalStore(subscribeNews, getNews);
  const dialog = useRef<HTMLDialogElement>(null);
  const [linkLabel, setLinkLabel] = useState('자세히 보기 →');
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => {
    if (noticeSeq === 0) return;
    setLinkLabel('자세히 보기 →');
    if (!dialog.current?.open) dialog.current?.showModal();
  }, [noticeSeq]);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const photo = notice ? hasNoticePhoto(notice) : false;
  // 전체 내용이 없는 옛 저장분은 카드에 보이던 요약을 대신 보여 준다.
  const text = notice ? notice.detail || notice.body || '자세한 내용이 없는 공지예요.' : '';
  // 자동으로 만든 업데이트 소식(id가 "update-"로 시작)은 항목별 목록으로, 사람이 쓴 공지는 글 그대로 보여 준다.
  const isAutoUpdate = Boolean(notice && typeof notice.id === 'string' && notice.id.startsWith('update-'));

  // "자세히 보기": 주소는 보내지 않고 공지 번호만 보낸다 (주소는 메인 프로세스가 직접 찾아서 열고 검사한다). 못 열면 버튼 글자로 잠깐 알려 준다.
  const openLink = async () => {
    let error = '';
    try {
      error = await window.launcher.openNoticeLink(notice?.id);
    } catch {
      error = '링크를 열지 못했어요.';
    }
    if (!error) return;
    setLinkLabel(error);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setLinkLabel('자세히 보기 →'), 2500);
  };

  return (
    <dialog
      ref={dialog}
      id="notice-dialog"
      className="notice-dialog"
      aria-labelledby="notice-dialog-title"
      onClick={(e) => e.target === e.currentTarget && closeDialog(dialog.current!)} // 창 바깥(어두운 막)을 누르면 닫는다.
    >
      <img className="notice-dialog-photo" id="notice-dialog-photo" alt="" hidden={!photo} src={photo ? notice!.imageUrl : undefined} />
      <div className="notice-dialog-body">
        <div className="notice-meta" id="notice-dialog-meta">
          {notice && (
            <>
              <NoticeChip notice={notice} />
              <span className="notice-date">{noticeDate(notice.date)}</span>
            </>
          )}
        </div>
        <h2 id="notice-dialog-title">{notice?.title}</h2>
        <p className="notice-dialog-text" id="notice-dialog-text" hidden={isAutoUpdate}>{isAutoUpdate ? '' : text}</p>
        <ul className="patch-notes notice-dialog-list" id="notice-dialog-list" hidden={!isAutoUpdate}>
          {isAutoUpdate && text.split('\n').filter(Boolean).map((line, i) => <UpdateNoteItem key={i} line={line} />)}
        </ul>
        {/* 링크가 있는 공지에만 보이는 "자세히 보기". 마우스를 올리면 실제 주소가 보인다 */}
        <div className="notice-dialog-foot" id="notice-dialog-foot" hidden={!notice?.link}>
          <button id="notice-dialog-link" type="button" title={notice?.link || ''} onClick={openLink}>{linkLabel}</button>
        </div>
      </div>
      <button className="icon-button notice-dialog-close" id="notice-dialog-close" type="button" title="닫기 (Esc)" aria-label="닫기" onClick={() => closeDialog(dialog.current!)}>
        <span className="icon" aria-hidden="true">{""}</span>
      </button>
    </dialog>
  );
}

// 전체 소식 목록의 카드: 왼쪽 사진(없으면 확성기 아이콘이 든 빈 칸), 오른쪽에 라벨·날짜, 제목, 요약 두 줄
const NEWS_STRIPE_LABELS = ['업데이트', '점검']; // 사진이 없을 때 줄무늬 빈 칸을 쓰는 라벨 (나머지는 그라데이션)
function NewsCard({ notice }: { notice: Notice }) {
  return (
    <article className="news-card" {...clickable(notice)}>
      {/* 사진은 호버 때 안에서 커지므로, 둥근 상자로 감싸 밖으로 안 삐져나오게 한다 */}
      <span className="news-card-thumb-box">
        {hasNoticePhoto(notice) ? (
          <img className="news-card-thumb" alt="" src={notice.imageUrl} /> // 장식용 사진이라 읽어 줄 글자는 제목이 대신한다
        ) : (
          // "이미지"라는 글자는 만들다 만 화면처럼 보여서, 소식을 뜻하는 확성기 아이콘만 흐리게 둔다
          <span className={`news-card-thumb empty${NEWS_STRIPE_LABELS.includes(notice.label) ? ' stripe' : ''}`}>
            <span className="icon" aria-hidden="true">{""}</span>
          </span>
        )}
      </span>
      <div className="news-card-body">
        <div className="news-card-top">
          <NoticeChip notice={notice} />
          <span className="notice-date">{noticeDate(notice.date)}</span>
        </div>
        <h3 className="news-card-title" title={notice.title}>{notice.title}</h3>
        {notice.body && <p className="news-card-text">{notice.body}</p>}
      </div>
    </article>
  );
}

// "전체 보기": 모든 소식을 카드 목록 창으로 보여 준다. 카드를 누르면 그 위에 크게보기 창이 겹쳐 뜨고, 닫으면 목록으로 돌아온다.
function NewsAllDialog() {
  const { result, allSeq } = useSyncExternalStore(subscribeNews, getNews);
  const dialog = useRef<HTMLDialogElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [filter, setFilter] = useState(''); // 고른 라벨 ('' = 전체)

  useEffect(() => {
    if (allSeq === 0) return;
    setFilter('');
    if (list.current) list.current.scrollTop = 0;
    if (!dialog.current?.open) dialog.current?.showModal();
  }, [allSeq]);

  const notices = result?.notices ?? [];
  // 소식에 실제로 있는 라벨만 알약으로 만든다 (고른 라벨이 사라졌으면 전체로 돌아간다)
  const labels = Object.keys(NOTICE_LABEL_KIND).filter((label) => notices.some((n) => n.label === label));
  const active = filter && labels.includes(filter) ? filter : '';
  const shown = active ? notices.filter((n) => n.label === active) : notices;
  const chip = (label: string, value: string) => (
    <button key={value || 'all'} className={`filter-chip news-filter${active === value ? ' active' : ''}`} type="button" aria-pressed={active === value} onClick={() => setFilter(value)}>
      {label}
    </button>
  );

  return (
    <dialog ref={dialog} id="news-all-dialog" className="notice-dialog news-all-dialog" aria-labelledby="news-all-title" onClick={(e) => e.target === e.currentTarget && closeDialog(dialog.current!)}>
      <div className="news-all-head">
        <button className="icon-button" id="news-all-close" type="button" title="홈으로 (Esc)" aria-label="홈으로 돌아가기" onClick={() => closeDialog(dialog.current!)}>
          <span className="icon" aria-hidden="true">{""}</span>
        </button>
        <h2 id="news-all-title">소식</h2>
        <span className="section-count" id="news-all-count">{`${shown.length}개`}</span>
        {/* 소식 종류 필터: "전체"와 지금 소식에 있는 라벨만 만든다 */}
        <div className="news-all-filters" id="news-all-filters" role="group" aria-label="소식 종류">
          {labels.length > 0 && [chip('전체', ''), ...labels.map((l) => chip(l, l))]}
        </div>
      </div>
      <div className="news-all-list" id="news-all-list" ref={list}>
        {shown.length > 0 ? shown.map((n) => <NewsCard key={n.id} notice={n} />) : <div className="news-empty">지금은 소식이 없어요.</div>}
      </div>
      <p className="news-all-foot">항목을 누르면 자세한 내용을 볼 수 있어요</p>
    </dialog>
  );
}

export default function NewsDialogs() {
  return (
    <>
      <NoticeDialog />
      <NewsAllDialog />
    </>
  );
}
