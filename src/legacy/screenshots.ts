import { $, makeEl } from './common';
import { formatSize, iconEl } from './mods';

// ---- 스크린샷 화면 ----
// 게임 폴더의 screenshots 폴더에 있는 사진을 최신순 카드로 보여 준다. 미리보기는 카드가 화면에 보일 때 하나씩 받아 온다 (사진이 많아도 느려지지 않게).
const shotGrid = $('shot-grid');
const shotsCount = $('shots-count');
let shotsRequest = 0; // 새로고침을 연달아 누르면 앞의 불러오기는 그만두게 하는 번호

const thumbObserver = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      thumbObserver.unobserve(entry.target);
      fillThumb(entry.target as HTMLElement);
    }
  },
  { root: document.querySelector<HTMLElement>('.content'), rootMargin: '300px' },
);

// 미리보기 칸 하나를 메인 프로세스가 줄여 준 작은 JPEG로 채운다. 못 받으면 사진 아이콘이 그대로 남는다.
async function fillThumb(box: HTMLElement) {
  try {
    const url = await window.launcher.getScreenshotThumb(box.dataset.name);
    if (typeof url === 'string' && url.startsWith('data:image/jpeg;base64,') && box.isConnected) {
      const img = document.createElement('img');
      img.alt = '';
      img.src = url;
      box.replaceChildren(img);
    }
  } catch {
    // 미리보기를 못 만들어도 카드는 눌러서 열 수 있다.
  }
}

function shotCard(shot: { name: string; mtimeMs: number; size: number }) {
  const card = makeEl('button', 'shot-card');
  card.type = 'button';
  card.title = '눌러서 사진 앱으로 크게 보기';
  const thumb = makeEl('span', 'shot-thumb');
  thumb.dataset.name = shot.name;
  thumb.append(iconEl(''));
  card.append(
    thumb,
    makeEl('span', 'shot-name', shot.name),
    makeEl('span', 'shot-info', `${new Date(shot.mtimeMs).toLocaleString('ko-KR')} · ${formatSize(shot.size)}`),
  );
  card.addEventListener('click', async () => {
    let error = '';
    try {
      error = await window.launcher.openScreenshot(shot.name);
    } catch {
      error = '알 수 없는 문제가 생겼어요.';
    }
    if (error) shotsCount.textContent = `사진을 열지 못했어요: ${error}`;
  });
  thumbObserver.observe(thumb);
  return card;
}

export async function loadScreenshots() {
  const request = ++shotsRequest;
  let shots = [];
  try {
    shots = await window.launcher.listScreenshots();
  } catch {
    shotsCount.textContent = '스크린샷 목록을 불러오지 못했어요.';
    return;
  }
  if (request !== shotsRequest) return;
  shotGrid.replaceChildren(...shots.map(shotCard));
  shotsCount.textContent = shots.length === 0 ? '' : `${shots.length}장`;
  $('shots-empty').hidden = shots.length > 0; // 하나도 없으면 빈 화면 대신 안내
}
// 따로 새로고침 버튼은 두지 않는다: 화면을 열 때마다 다시 읽고, 제목 줄 새로고침·F5도 같은 일을 한다

// 폴더 열기: 탐색기로 스크린샷 폴더를 연다. 열지 못하면 아래 글자로 알려 준다.
$('shots-open-folder').addEventListener('click', async () => {
  let error = '';
  try {
    error = await window.launcher.openScreenshotsFolder();
  } catch {
    error = '알 수 없는 문제가 생겼어요.';
  }
  if (error) shotsCount.textContent = `폴더를 열지 못했어요: ${error}`;
});
