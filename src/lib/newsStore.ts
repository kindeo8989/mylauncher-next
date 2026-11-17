// 홈의 소식(공지)을 모아 두는 곳. 홈의 소식 패널, 공지 크게보기 창, 전체 소식 창(React)이 같이 쓴다.
// 메인 프로세스가 GitHub의 공지 이슈를 가져와 글자만 정리해서 보내 준다. 10분마다 다시 확인한다.

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Json = any;

export interface Notice {
  id: string;
  label: string;
  title: string;
  date: string;
  body?: string; // 카드에 보이는 요약
  detail?: string; // 크게보기의 전체 내용
  imageUrl?: string;
  link?: string;
}

export interface NoticeResult {
  ok: boolean;
  error?: string;
  fromCache?: boolean;
  notices: Notice[];
}

export const NOTICE_CHECK_INTERVAL_MS = 10 * 60 * 1000;
export const NEWS_COLLAPSED_COUNT = 3; // 처음에는 큰 카드 1장 + 한 줄 2개만 보인다
// 알약 색 종류 (전체 소식의 필터 알약도 이 순서로 나온다)
export const NOTICE_LABEL_KIND: Record<string, string> = { 공지: 'ok', 업데이트: 'warn', 이벤트: 'muted', 점검: 'danger' };

// 메인 프로세스가 검사하고 다시 만든 JPEG(data URL)만 사진으로 쓴다. 그 모양이 아니면 사진 없이 보여 준다.
const PHOTO_PREFIX = 'data:image/jpeg;base64,';
export const hasNoticePhoto = (notice: Notice) => typeof notice.imageUrl === 'string' && notice.imageUrl.startsWith(PHOTO_PREFIX);

// "2026-10-18" → "10월 18일"
export function noticeDate(date: string) {
  const [, month, day] = /^\d{4}-(\d{2})-(\d{2})$/.exec(date) || [];
  return month ? `${Number(month)}월 ${Number(day)}일` : date;
}

interface NewsState {
  result: NoticeResult | null; // 아직 못 받았으면 null (뼈대 화면)
  notice: Notice | null; // 크게보기 창이 가장 최근에 연 공지 (닫히는 동안에도 내용이 남아 있게 둔다)
  noticeSeq: number; // 공지 크게보기를 열 때마다 올라간다
  allSeq: number; // 전체 소식 창을 열 때마다 올라간다
}
let state: NewsState = { result: null, notice: null, noticeSeq: 0, allSeq: 0 };
const listeners = new Set<() => void>();
function set(patch: Partial<NewsState>) {
  state = { ...state, ...patch };
  listeners.forEach((fn) => fn());
}
export function subscribeNews(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export const getNews = () => state;

export const openNotice = (notice: Notice) => set({ notice, noticeSeq: state.noticeSeq + 1 });
export const openAllNews = () => set({ allSeq: state.allSeq + 1 });

let lastJson = '';
function render(result: NoticeResult) {
  // 내용이 그대로면 다시 그리지 않는다 (10분마다 확인해도 보던 위치가 튀지 않게).
  const json = JSON.stringify(result);
  if (json === lastJson) return;
  lastJson = json;
  set({ result });
}

let running = false;
let rerunWanted = false;
let lastCheckAt = 0;
// cachedOnly=true: 인터넷을 거치지 않고 저장된 공지·사진만 다시 가져온다 (사진이 새로 저장됐을 때).
export async function refreshNotices(cachedOnly = false, force = false) {
  if (running) {
    if (cachedOnly) rerunWanted = true; // 확인 중에 사진이 도착했으면 끝난 뒤 한 번 더 그린다
    return;
  }
  // 창이 가려져 있으면 인터넷 확인은 건너뛴다. (앱을 켠 직후 첫 확인(force)은 가려져 있어도 한다. 안 그러면 "불러오는 중"에서 멈춘다.)
  if (document.hidden && !cachedOnly && !force) return;
  if (!cachedOnly) lastCheckAt = Date.now();
  running = true;
  try {
    render((await window.launcher.getNotices(cachedOnly)) as Json);
  } catch {
    render({ ok: false, error: '소식을 불러오는 중 문제가 생겼어요.', notices: [], fromCache: false });
  } finally {
    running = false;
    if (rerunWanted) {
      rerunWanted = false;
      refreshNotices(true);
    }
  }
}

// 켤 때 한 번: 바로 확인하고, 10분마다 다시 확인한다. 돌려주는 함수를 부르면 멈춘다.
export function startNews() {
  refreshNotices(false, true);
  const timer = setInterval(() => refreshNotices(), NOTICE_CHECK_INTERVAL_MS);
  // 가려져 있다가 다시 보이면, 마지막 확인이 오래됐을 때 바로 다시 확인한다.
  const onVisible = () => {
    if (!document.hidden && Date.now() - lastCheckAt > NOTICE_CHECK_INTERVAL_MS) refreshNotices();
  };
  document.addEventListener('visibilitychange', onVisible);
  const stopUpdated = window.launcher.onNoticesUpdated(() => refreshNotices(true));
  return () => {
    clearInterval(timer);
    document.removeEventListener('visibilitychange', onVisible);
    stopUpdated();
  };
}
