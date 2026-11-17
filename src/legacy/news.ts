import { $, makeEl } from './common';
import type { Json } from './types';
import { closeDialog } from '../lib/ui';
import { iconEl } from './mods';
import { refreshNavButtons } from './nav-bridge';

// ---- 홈: 소식 패널 ----
// 메인 프로세스가 GitHub의 공지 이슈를 가져와 글자만 정리해서 보내 준다. 10분마다 다시 확인한다.
// 글자는 makeEl(textContent)로만 넣어서, 내용에 HTML이 섞여도 실행되지 않게 한다.
const newsList = $('news-list');
const newsToggle = $('news-toggle');
const noticeStatus = $('notice-status');
const NOTICE_CHECK_INTERVAL_MS = 10 * 60 * 1000;
const NEWS_COLLAPSED_COUNT = 3; // 처음에는 큰 카드 1장 + 한 줄 2개만 보인다
const NOTICE_LABEL_KIND = { 공지: 'ok', 업데이트: 'warn', 이벤트: 'muted', 점검: 'danger' }; // 알약 색 종류 (전체 소식의 필터 알약도 이 순서로 나온다)

// 메인 프로세스가 검사하고 다시 만든 JPEG(data URL)만 사진으로 쓴다. 그 모양이 아니면 사진 없이 보여 준다.
const PHOTO_PREFIX = 'data:image/jpeg;base64,';
const hasNoticePhoto = (notice: Json) => typeof notice.imageUrl === 'string' && notice.imageUrl.startsWith(PHOTO_PREFIX);

// "2026-10-18" → "10월 18일" / "10.18"
function dateParts(date: string) {
  const [, month, day] = /^\d{4}-(\d{2})-(\d{2})$/.exec(date) || [];
  return month ? { long: `${Number(month)}월 ${Number(day)}일`, short: `${month}.${day}` } : { long: date, short: date };
}

// 누르거나 Enter/Space를 누르면 크게 본다.
function makeClickable(el: HTMLElement, notice: Json) {
  el.setAttribute('role', 'button');
  el.tabIndex = 0;
  el.setAttribute('aria-label', `${notice.title} 크게 보기`);
  el.addEventListener('click', () => openNotice(notice));
  el.addEventListener('keydown', (event: KeyboardEvent) => {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      openNotice(notice);
    }
  });
}

const noticeChip = (notice: Json) => makeEl('span', `chip ${NOTICE_LABEL_KIND[notice.label as keyof typeof NOTICE_LABEL_KIND] || 'muted'}`, notice.label);

// 첫 소식: 사진(있으면) + 라벨·날짜 + 제목
function newsFeature(notice: Json) {
  const card = makeEl('article', 'news-feature');
  makeClickable(card, notice);
  if (hasNoticePhoto(notice)) {
    const photo = makeEl('img', 'news-photo');
    photo.alt = ''; // 장식용 사진이라 읽어 줄 글자는 제목이 대신한다
    photo.src = notice.imageUrl;
    card.classList.add('has-photo'); // 사진이 카드 전체를 채우고, 글은 그 위(아래쪽 어두운 바탕)에 올라간다
    card.append(photo);
  }
  const body = makeEl('div', 'news-feature-body');
  const meta = makeEl('div', 'notice-meta');
  meta.append(noticeChip(notice), makeEl('span', 'notice-date', dateParts(notice.date).long));
  const title = makeEl('h3', '', notice.title);
  title.title = notice.title;
  body.append(meta, title);
  card.append(body);
  return card;
}

// 나머지 소식: 한 줄 (라벨, 제목, 날짜)
function newsRow(notice: Json) {
  const row = makeEl('article', 'news-row');
  makeClickable(row, notice);
  const title = makeEl('span', 'news-row-title', notice.title);
  title.title = notice.title;
  row.append(noticeChip(notice), title, makeEl('span', 'notice-date', dateParts(notice.date).long));
  return row;
}

// 창을 열면 포커스가 창 안 첫 버튼으로, 닫으면 창을 열었던 버튼으로 돌아간다 (브라우저 기본 동작).
// 키보드 사용자가 제자리를 잃지 않게 이 동작을 막지 않는다. 마우스로 눌렀을 때는 :focus-visible이라 테두리가 보이지 않는다.

// 창 닫기는 lib/ui.ts의 closeDialog를 쓴다 (닫히는 움직임은 CSS가 맡는다).
// Esc 키로 닫을 때도 같은 애니메이션을 쓴다
document.querySelectorAll<HTMLDialogElement>('dialog').forEach((dialog) =>
  dialog.addEventListener('cancel', (event) => {
    event.preventDefault();
    closeDialog(dialog);
  }),
);

// 업데이트 소식의 한 줄("제목: 설명")을 목록 항목으로 만든다. 제목은 굵게 윗줄에, 설명은 그 아래에 둔다.
// 콜론이 없거나 앞부분이 너무 길면 제목이 아닌 것으로 보고 한 줄 그대로 보여 준다.
function updateNoteItem(line: string) {
  const item = makeEl('li', '');
  const colon = line.indexOf(':');
  if (colon > 0 && colon <= 40 && line.slice(colon + 1).trim()) {
    item.append(makeEl('strong', 'note-title', line.slice(0, colon).trim()), makeEl('span', 'note-desc', line.slice(colon + 1).trim()));
  } else {
    item.append(makeEl('span', 'note-desc', line));
  }
  return item;
}

// 공지 크게보기: 사진(있으면)과 제목, 라벨, 날짜, 전체 내용을 큰 창으로 보여 준다.
const noticeDialog = $('notice-dialog');
function openNotice(notice: Json) {
  const photo = $('notice-dialog-photo');
  const hasPhoto = hasNoticePhoto(notice);
  photo.hidden = !hasPhoto;
  photo.src = hasPhoto ? notice.imageUrl : '';
  $('notice-dialog-meta').replaceChildren(noticeChip(notice), makeEl('span', 'notice-date', dateParts(notice.date).long));
  $('notice-dialog-title').textContent = notice.title;
  // 전체 내용이 없는 옛 저장분은 카드에 보이던 요약을 대신 보여 준다.
  const text = notice.detail || notice.body || '자세한 내용이 없는 공지예요.';
  // 자동으로 만든 업데이트 소식(id가 "update-"로 시작)은 항목별 목록으로, 사람이 쓴 공지는 글 그대로 보여 준다.
  const isAutoUpdate = typeof notice.id === 'string' && notice.id.startsWith('update-');
  const list = $('notice-dialog-list');
  list.hidden = !isAutoUpdate;
  $('notice-dialog-text').hidden = isAutoUpdate;
  if (isAutoUpdate) list.replaceChildren(...text.split('\n').filter(Boolean).map(updateNoteItem));
  else $('notice-dialog-text').textContent = text;
  // 링크가 있는 공지에만 "자세히 보기"를 보여 준다. 마우스를 올리면 실제 주소가 보인다.
  const linkButton = $('notice-dialog-link');
  $('notice-dialog-foot').hidden = !notice.link;
  linkButton.title = notice.link || '';
  linkButton.textContent = '자세히 보기 →';
  openedNoticeId = notice.id;
  noticeDialog.showModal();
  refreshNavButtons();
}
$('notice-dialog-close').addEventListener('click', () => closeDialog(noticeDialog));
// "자세히 보기": 주소는 보내지 않고 공지 번호만 보낸다 (주소는 메인 프로세스가 직접 찾아서 열고 검사한다). 못 열면 버튼 글자로 잠깐 알려 준다.
let openedNoticeId: Json = null;
let noticeLinkTimer: Json = null;
$('notice-dialog-link').addEventListener('click', async () => {
  let error = '';
  try {
    error = await window.launcher.openNoticeLink(openedNoticeId);
  } catch {
    error = '링크를 열지 못했어요.';
  }
  if (!error) return;
  const button = $('notice-dialog-link');
  button.textContent = error;
  clearTimeout(noticeLinkTimer);
  noticeLinkTimer = setTimeout(() => (button.textContent = '자세히 보기 →'), 2500);
});
// 창 바깥(어두운 막)을 누르면 닫는다.
noticeDialog.addEventListener('click', (event: Event) => {
  if (event.target === noticeDialog) closeDialog(noticeDialog);
});

// 공지가 없거나 아직 못 가져왔을 때 보여 주는 안내
const newsMessage = (text: string) => makeEl('div', 'news-empty', text);

let lastNotices: Json[] = [];
// 홈의 소식 패널에는 처음 몇 개만 보인다 (큰 카드 1장 + 한 줄 2개).
function drawNews() {
  const shown = lastNotices.slice(0, NEWS_COLLAPSED_COUNT);
  newsList.replaceChildren(...shown.map((notice, i) => (i === 0 ? newsFeature(notice) : newsRow(notice))));
}

// 전체 소식 목록의 카드: 왼쪽 사진(없으면 확성기 아이콘이 든 빈 칸), 오른쪽에 라벨·날짜, 제목, 요약 두 줄
const NEWS_STRIPE_LABELS = ['업데이트', '점검']; // 사진이 없을 때 줄무늬 빈 칸을 쓰는 라벨 (나머지는 그라데이션)
function newsCard(notice: Json) {
  const card = makeEl('article', 'news-card');
  makeClickable(card, notice);
  let thumb;
  if (hasNoticePhoto(notice)) {
    thumb = makeEl('img', 'news-card-thumb');
    thumb.alt = ''; // 장식용 사진이라 읽어 줄 글자는 제목이 대신한다
    thumb.src = notice.imageUrl;
  } else {
    // "이미지"라는 글자는 만들다 만 화면처럼 보여서, 소식을 뜻하는 확성기 아이콘만 흐리게 둔다
    thumb = makeEl('span', `news-card-thumb empty${NEWS_STRIPE_LABELS.includes(notice.label) ? ' stripe' : ''}`);
    const mark = iconEl('');
    mark.setAttribute('aria-hidden', 'true');
    thumb.append(mark);
  }
  const body = makeEl('div', 'news-card-body');
  const top = makeEl('div', 'news-card-top');
  top.append(noticeChip(notice), makeEl('span', 'notice-date', dateParts(notice.date).long)); // 홈 큰 카드·크게보기와 같이 라벨 옆에 "10월 18일"
  const title = makeEl('h3', 'news-card-title', notice.title);
  title.title = notice.title;
  body.append(top, title);
  if (notice.body) body.append(makeEl('p', 'news-card-text', notice.body));
  // 사진은 호버 때 안에서 커지므로, 둥근 상자로 감싸 밖으로 안 삐져나오게 한다
  const box = makeEl('span', 'news-card-thumb-box');
  box.append(thumb);
  card.append(box, body);
  return card;
}

// "전체 보기": 모든 소식을 카드 목록 창으로 보여 준다. 카드를 누르면 그 위에 크게보기 창이 겹쳐 뜨고, 닫으면 목록으로 돌아온다.
// 소식이 없거나 3개 이하여도 항상 누를 수 있다 (없으면 "소식이 없어요"가 보인다).
const newsAllDialog = $('news-all-dialog');
let newsAllFilter = ''; // 고른 라벨 ('' = 전체)
function drawAllNews() {
  // 소식에 실제로 있는 라벨만 알약으로 만든다 (고른 라벨이 사라졌으면 전체로 돌아간다)
  const labels = Object.keys(NOTICE_LABEL_KIND).filter((label) => lastNotices.some((notice) => notice.label === label));
  if (newsAllFilter && !labels.includes(newsAllFilter)) newsAllFilter = '';
  const makeFilter = (label: string, value: string) => {
    const button = makeEl('button', `filter-chip news-filter${newsAllFilter === value ? ' active' : ''}`, label);
    button.type = 'button';
    button.setAttribute('aria-pressed', String(newsAllFilter === value));
    button.addEventListener('click', () => {
      newsAllFilter = value;
      drawAllNews();
    });
    return button;
  };
  $('news-all-filters').replaceChildren(...(labels.length > 0 ? [makeFilter('전체', ''), ...labels.map((label) => makeFilter(label, label))] : []));
  const shown = newsAllFilter ? lastNotices.filter((notice) => notice.label === newsAllFilter) : lastNotices;
  $('news-all-list').replaceChildren(...(shown.length > 0 ? shown.map(newsCard) : [newsMessage('지금은 소식이 없어요.')]));
  $('news-all-count').textContent = `${shown.length}개`;
}
function openAllNews() {
  newsAllFilter = '';
  drawAllNews();
  $('news-all-list').scrollTop = 0;
  newsAllDialog.showModal();
  refreshNavButtons();
}
newsToggle.addEventListener('click', openAllNews);
$('news-all-close').addEventListener('click', () => closeDialog(newsAllDialog));
newsAllDialog.addEventListener('click', (event: Event) => {
  if (event.target === newsAllDialog) closeDialog(newsAllDialog);
});

let lastNoticeJson = '';
function renderNotices(result: Json) {
  // 내용이 그대로면 다시 그리지 않는다 (10분마다 확인해도 보던 위치가 튀지 않게).
  const json = JSON.stringify(result);
  if (json === lastNoticeJson) return;
  lastNoticeJson = json;

  lastNotices = result.notices;
  if (lastNotices.length > 0) drawNews();
  else {
    newsList.replaceChildren(newsMessage(result.ok ? '지금은 소식이 없어요.' : '소식을 가져오지 못했어요.'));
  }
  // 전체 소식 창이 열려 있을 때 사진이 새로 도착하면 보던 위치를 지키며 다시 그린다
  if (newsAllDialog.open) {
    const y = $('news-all-list').scrollTop;
    drawAllNews();
    $('news-all-list').scrollTop = y;
  }

  // 가져오기에 실패했을 때만 이유를 작게 알려 준다.
  noticeStatus.hidden = result.ok;
  if (!result.ok) noticeStatus.textContent = result.fromCache ? `${result.error} 마지막으로 받은 소식을 보여 줘요.` : result.error;
}

let noticeCheckRunning = false;
let noticeRerunWanted = false;
// cachedOnly=true: 인터넷을 거치지 않고 저장된 공지·사진만 다시 가져온다 (사진이 새로 저장됐을 때).
let lastNoticeCheckAt = 0;
export async function refreshNotices(cachedOnly = false, force = false) {
  if (noticeCheckRunning) {
    if (cachedOnly) noticeRerunWanted = true; // 확인 중에 사진이 도착했으면 끝난 뒤 한 번 더 그린다
    return;
  }
  // 창이 가려져 있으면 인터넷 확인은 건너뛴다. (앱을 켠 직후 첫 확인(force)은 가려져 있어도 한다. 안 그러면 "불러오는 중"에서 멈춘다.)
  if (document.hidden && !cachedOnly && !force) return;
  if (!cachedOnly) lastNoticeCheckAt = Date.now();
  noticeCheckRunning = true;
  try {
    renderNotices(await window.launcher.getNotices(cachedOnly));
  } catch {
    renderNotices({ ok: false, error: '소식을 불러오는 중 문제가 생겼어요.', notices: [], fromCache: false });
  } finally {
    noticeCheckRunning = false;
    if (noticeRerunWanted) {
      noticeRerunWanted = false;
      refreshNotices(true);
    }
  }
}
// 처음 불러오는 동안: 큰 카드 1장 + 한 줄 2개 자리에 빈 뼈대를 보여 준다 (모양은 tauri.css). 글은 화면 읽기 프로그램용으로만 둔다.
{
  const skeleton = makeEl('div', 'skeleton news-skeleton');
  skeleton.setAttribute('role', 'status');
  skeleton.setAttribute('aria-label', '소식을 불러오는 중…');
  skeleton.append(makeEl('span', 'skeleton-block feature'), makeEl('span', 'skeleton-block row'), makeEl('span', 'skeleton-block row'));
  newsList.replaceChildren(skeleton);
}
// 시작할 때 한 번 (src/legacy/index.ts가 모든 파일을 불러온 뒤에 부른다)
export function startNews() {
  refreshNotices(false, true);
  setInterval(() => refreshNotices(), NOTICE_CHECK_INTERVAL_MS);
}
// 가려져 있다가 다시 보이면, 마지막 확인이 오래됐을 때 바로 다시 확인한다.
document.addEventListener('visibilitychange', () => {
  if (!document.hidden && Date.now() - lastNoticeCheckAt > NOTICE_CHECK_INTERVAL_MS) refreshNotices();
});
window.launcher.onNoticesUpdated(() => refreshNotices(true));
