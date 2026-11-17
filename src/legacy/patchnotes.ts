import { $, makeEl } from './common';
import type { Json } from './types';
import { isManagedInstance } from './play';
import { settingsMeta } from './settings';

// ---- 패치노트 화면 ----
// 모드팩 탭은 모드 저장소의 changelog.tson, 런처 탭은 런처 저장소의 릴리스 설명이다 (가져오는 곳은 patchnotes.ts).
const PATCH_LABEL = { mods: '모드팩', launcher: '런처' };
// entries: 최신순 버전 목록, selected: 오른쪽에 보여 줄 버전의 순서 번호, query: 검색어
export const patchView: { kind: string; request: number; entries: Json[]; selected: number; query: string } = { kind: 'mods', request: 0, entries: [], selected: 0, query: '' };
export let installedModpack: string | null = null;
export function setInstalledModpack(value: string) {
  installedModpack = value;
}
// // 마지막으로 끝까지 받은 모드팩 버전 (모드 목록에서 알려 준다. 모르면 null)

// 런처 버전은 0으로 시작하는데 -beta가 안 붙어 있으면 "베타"를 붙여 보여 준다. 버전에 이미 -beta가 있으면 중복해서 붙이지 않는다.
function patchTitle(kind: string, version: string) {
  const needsBeta = kind === 'launcher' && version.startsWith('0.') && !version.includes('-');
  return needsBeta ? `런처 베타 ${version}` : `${(PATCH_LABEL as Record<string, string>)[kind]} ${version}`;
}

// 지금 내 버전: 모드팩은 마지막으로 받은 버전, 런처는 실행 중인 런처 버전
function myPatchVersion(kind: string) {
  if (kind === 'mods') {
    // 서버 인스턴스는 마지막으로 받은 서버 모드팩 버전, 그 밖의 인스턴스는 모드팩으로 설치한 버전
    if (typeof isManagedInstance === 'function' && !isManagedInstance()) return (settingsMeta && settingsMeta.info.pack && settingsMeta.info.pack.version) || null;
    return installedModpack;
  }
  return settingsMeta ? settingsMeta.info.launcherVersion.replace(/^v/i, '') : null;
}

// 첫 줄에서 제목이 될 앞부분을 고른다 ("잠재능력 옵션이 늘었어요 — 장갑…" → "잠재능력 옵션이 늘었어요").
// "(관리자) " 같은 앞 꼬리표는 뗀다. 깔끔하게 자를 곳이 없거나 너무 길면 null (문장 중간에서 끊긴 제목을 만들지 않으려고).
const HEADLINE_MAX = 34;
function noteHeadline(note: Json) {
  const text = note.replace(/^\s*[([][^)\]]{1,12}[)\]]\s*/, '');
  const head = text.split(/ — | - | → |: |, |\. | \(/)[0].trim();
  // "전사"처럼 너무 짧은 앞부분은 제목으로 어색해서(4글자 미만) "모드팩 1.0 업데이트"로 대신한다
  return head.length >= 4 && head.length <= HEADLINE_MAX ? head : null;
}

// 일지 제목: changelog에 적은 제목(title)이 있으면 그대로 쓴다.
// 없으면 첫 줄의 앞부분을 쓰고, 첫 줄로 못 만들면 "모드팩 0.55.1 업데이트".
// withCount: 바뀐 점이 더 있으면 "외 N가지"를 붙인다 (오른쪽 큰 제목만. 왼쪽 목록은 좁아서 잘려 보인다).
function patchHeadline(kind: string, entry: Json, withCount?: boolean) {
  // 제목이 버전 숫자와 같으면("1.0.0-beta") 바로 위의 버전과 같은 말이 두 번 나오므로 제목으로 쓰지 않는다
  if (entry.title && entry.title !== entry.version) return entry.title;
  const head = entry.notes.length > 0 ? noteHeadline(entry.notes[0]) : null;
  if (!head) return `${patchTitle(kind, entry.version)} 업데이트`;
  return withCount && entry.notes.length > 1 ? `${head} 외 ${entry.notes.length - 1}가지` : head;
}

function patchMatches(entry: Json, query: string) {
  return entry.version.includes(query) || (entry.title || '').toLowerCase().includes(query) || entry.notes.some((note: Json) => note.toLowerCase().includes(query));
}

// 글자 안의 검색어에 형광펜(<mark>)을 칠한다. 인터넷에서 온 글이라 HTML로 해석하지 않고 글자 조각으로만 넣는다.
function appendHighlighted(el: HTMLElement, text: string, query: string) {
  if (!query) {
    el.append(text);
    return;
  }
  const lower = text.toLowerCase();
  let from = 0;
  let at = lower.indexOf(query);
  while (at !== -1) {
    if (at > from) el.append(text.slice(from, at));
    el.append(makeEl('mark', '', text.slice(at, at + query.length)));
    from = at + query.length;
    at = lower.indexOf(query, from);
  }
  if (from < text.length) el.append(text.slice(from));
}

// 내 버전이 목록에 있을 때만 그보다 새 버전을 "새로 받을 내용"으로 본다 (내 버전을 모르면 아무것도 표시하지 않는다).
function patchMarks(kind: string) {
  const mine = myPatchVersion(kind);
  const mineIndex = mine ? patchView.entries.findIndex((entry) => entry.version === mine) : -1;
  return { mineIndex, isNew: (i: number) => mineIndex > 0 && i < mineIndex };
}

// 날짜 글자 "2026-10-23"을 "10월 23일"(목록의 날짜 묶음) / "2026년 10월 23일"(오른쪽 위)로 바꾼다. 모양이 다르면 그대로.
export function patchDate(date: string, withYear: Json) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date || '');
  if (!match) return date || '';
  const monthDay = `${Number(match[2])}월 ${Number(match[3])}일`;
  // 목록에서도 올해가 아닌 날짜는 연도를 붙인다 ("1월 19일" 다음에 지난해 "11월 19일"이 오면 순서가 뒤집힌 것처럼 보여서)
  const otherYear = Number(match[1]) !== new Date().getFullYear();
  return withYear || otherYear ? `${match[1]}년 ${monthDay}` : monthDay;
}

// 왼쪽 목록을 그리고, 이어서 오른쪽 일지도 다시 그린다. 같은 날짜의 버전은 날짜 제목 아래에 묶는다.
export function drawPatchList() {
  const { kind, entries } = patchView;
  const query = patchView.query.trim().toLowerCase();
  const shown = entries.map((_, i) => i).filter((i) => !query || patchMatches(entries[i], query));
  if (shown.length > 0 && !shown.includes(patchView.selected)) patchView.selected = shown[0];
  const marks = patchMarks(kind);

  $('patch-found').hidden = !query;
  $('patch-found').textContent =
    shown.length > 0 ? `"${patchView.query.trim()}" 들어간 업데이트 ${shown.length}개` : '찾는 내용이 없어요. 다른 말로 찾아보세요.';
  const rows = [];
  let lastDate = null;
  for (const i of shown) {
    const entry = entries[i];
    if (entry.date !== lastDate) {
      lastDate = entry.date;
      if (entry.date) rows.push(makeEl('div', 'patch-group', patchDate(entry.date, false)));
    }
    const item = makeEl('button', 'patch-item');
    item.type = 'button';
    item.dataset.index = String(i);
    item.classList.toggle('active', i === patchView.selected);
    if (i === patchView.selected) item.setAttribute('aria-current', 'true');
    // 첫 줄: 버전 + 표시(내 버전 칩, 새로 받을 내용은 금색 점), 둘째 줄: 일지 제목
    const top = makeEl('span', 'patch-item-top');
    top.append(makeEl('span', 'patch-item-version', entry.version));
    if (i === marks.mineIndex) top.append(makeEl('span', 'chip muted', '내 버전'));
    if (marks.isNew(i)) {
      const dot = makeEl('span', 'patch-dot');
      dot.setAttribute('aria-hidden', 'true');
      top.append(dot);
    }
    item.append(top, makeEl('span', 'patch-item-title', entry.title || entry.notes.length > 0 ? patchHeadline(kind, entry) : '바뀐 내용 없음'));
    item.title = marks.isNew(i) ? `${patchTitle(kind, entry.version)} · 새로 받을 내용` : patchTitle(kind, entry.version);
    rows.push(item);
  }
  $('patch-list').replaceChildren(...rows);
  drawPatchView(shown, query, marks);
}

// 다음에 그릴 오른쪽 한 쪽이 들어오는 방향: 'next'(더 새 버전, 오른쪽에서) / 'prev'(더 옛 버전, 왼쪽에서) / null(애니메이션 없음).
// 버전을 골랐을 때만 정해 두고, 한 번 그리면 지운다 (검색 글자를 칠 때처럼 같은 버전을 다시 그릴 때는 움직이지 않는다).
let patchSlide: Json = null;

// 오른쪽 일지 한 쪽: 위는 고른 버전의 제목·바뀐 내용(길면 칸 안에서 스크롤), 맨 아래 고정 줄에 이전/다음 버전 버튼.
// 버튼 줄은 칸 높이와 상관없이 늘 같은 자리에 있어서, 계속 눌러 넘겨도 마우스를 움직이지 않아도 된다.
function drawPatchView(shown: Json, query: string, marks: Json) {
  const view = $('patch-view');
  // 찾는 내용이 없어도 오른쪽 칸은 남기고 빈 안내를 보여 준다 (칸이 사라지면 화면 2/3가 텅 빈다)
  view.hidden = false;
  if (shown.length === 0) {
    const empty = makeEl('div', 'empty-state');
    empty.append(makeEl('p', 'empty-title', '찾는 업데이트가 없어요'), makeEl('p', 'versions', '다른 말로 찾아보세요'));
    view.replaceChildren(empty);
    return;
  }
  const { kind, entries, selected } = patchView;
  const entry = entries[selected];

  const head = makeEl('div', 'patch-view-head');
  head.append(makeEl('span', '', patchTitle(kind, entry.version)));
  if (selected === 0) head.append(makeEl('span', 'chip ok', '최신'));
  if (marks.isNew(selected)) head.append(makeEl('span', 'chip accent', '새로 받을 내용'));
  if (selected === marks.mineIndex) head.append(makeEl('span', 'chip muted', '내 버전'));
  if (entry.date) head.append(makeEl('span', 'patch-date', patchDate(entry.date, true)));

  const title = makeEl('h2', 'patch-view-title');
  appendHighlighted(title, entry.title || entry.notes.length > 0 ? patchHeadline(kind, entry, true) : patchTitle(kind, entry.version), query);

  const body = makeEl('div', 'patch-view-body');
  if (entry.notes.length === 0) {
    body.append(makeEl('p', 'patch-empty', '바뀐 내용이 따로 적혀 있지 않아요.'));
  } else {
    const list = makeEl('ul', 'patch-notes');
    list.append(
      ...entry.notes.map((note: Json, i: number) => {
        const li = makeEl('li');
        li.style.setProperty('--i', String(i)); // 줄마다 조금씩 늦게 나타나는 순서
        appendHighlighted(li, note, query);
        return li;
      }),
    );
    body.append(list);
  }

  // 목록에 보이는 버전 안에서만 넘긴다 (검색 중이면 찾은 버전끼리)
  const at = shown.indexOf(selected);
  const older = shown[at + 1];
  const newer = shown[at - 1];
  const nav = makeEl('div', 'patch-view-nav');
  const prevButton = makeEl('button', 'secondary-button');
  const nextButton = makeEl('button', 'secondary-button');
  prevButton.append(makeEl('span', 'icon', ''), older === undefined ? '이전 버전 없음' : `이전 버전 ${entries[older].version}`);
  nextButton.append(newer === undefined ? '다음 버전 없음' : `다음 버전 ${entries[newer].version}`, makeEl('span', 'icon', ''));
  prevButton.querySelector<HTMLElement>('.icon')!.setAttribute('aria-hidden', 'true');
  nextButton.querySelector<HTMLElement>('.icon')!.setAttribute('aria-hidden', 'true');
  prevButton.type = 'button';
  nextButton.type = 'button';
  prevButton.disabled = older === undefined;
  nextButton.disabled = newer === undefined;
  prevButton.addEventListener('click', () => selectPatch(older, 'prev'));
  nextButton.addEventListener('click', () => selectPatch(newer, 'next'));
  nav.append(prevButton, nextButton);

  const main = makeEl('div', 'patch-view-main');
  main.append(head, title, body);
  if (patchSlide) {
    // 버전을 골라서 바뀔 때만 제목과 줄이 차례로 떠오른다 (검색 글자를 칠 때는 움직이지 않는다). 움직임은 tauri.css "움직임 조정"
    main.dataset.slide = patchSlide;
  }
  patchSlide = null;
  view.replaceChildren(main, nav);
}

// from: 'prev'/'next' 버튼으로 넘겼으면 다시 그린 뒤에도 같은 버튼에 키보드 초점을 둔다 (연달아 Enter로 넘길 수 있게)
function selectPatch(index: number, from?: string) {
  if (index === undefined) return;
  if (index !== patchView.selected) patchSlide = index < patchView.selected ? 'next' : 'prev'; // 번호가 작을수록 새 버전
  patchView.selected = index;
  drawPatchList();
  const active = $('patch-list').querySelector('.patch-item.active');
  // 고른 줄이 안 보이면 목록을 부드럽게 굴려서 보이게 한다 (움직임 줄이기를 켰으면 바로)
  const reduce = document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (active) active.scrollIntoView({ block: 'nearest', behavior: reduce ? 'auto' : 'smooth' });
  if (from) {
    const button = $('patch-view').querySelectorAll('.patch-view-nav button')[from === 'prev' ? 0 : 1];
    if (button && !button.disabled) button.focus();
  }
}

$('patch-list').addEventListener('click', (event: Event) => {
  const item = (event.target as HTMLElement).closest<HTMLElement>('.patch-item');
  if (item) selectPatch(Number(item.dataset.index));
});
$('patch-search').addEventListener('input', () => {
  patchView.query = $('patch-search').value;
  drawPatchList();
});

function drawPatchNotes(kind: string, result: Json) {
  const label = (PATCH_LABEL as Record<string, string>)[kind];
  const failed = !result.ok;
  const hasEntries = result.entries.length > 0;
  $('patch-error').hidden = !(failed && !hasEntries);
  if (failed && !hasEntries) $('patch-error').textContent = `${label} 패치노트를 불러오지 못했어요. ${result.error} 위의 새로고침(F5)으로 다시 해 볼 수 있어요.`;
  // 다시 불러와도 보고 있던 버전을 유지한다 (없어졌으면 최신으로)
  const current = patchView.entries[patchView.selected];
  patchView.entries = result.entries;
  const keep = current ? result.entries.findIndex((entry: Json) => entry.version === current.version) : -1;
  patchView.selected = keep >= 0 ? keep : 0;
  $('patch-split').hidden = !hasEntries;
  $('patch-skeleton').hidden = true;
  if (hasEntries) drawPatchList();
  // 새로 불러온 목록이면 "새로 받을 내용" 금색 점이 한 번 은은하게 빛난다 (tauri.css .glow-dots)
  if (hasEntries && !current) {
    const list = $('patch-list');
    list.classList.remove('glow-dots');
    void list.offsetWidth;
    list.classList.add('glow-dots');
    setTimeout(() => list.classList.remove('glow-dots'), 2600);
  }
  if (!current) $('patch-list').scrollTop = 0; // 새로 그린 목록(탭을 바꾼 경우 등)은 맨 위부터 보여 준다
  // 업데이트 개수는 검색칸 안내 글자로 보여 준다. 위의 알림 줄은 문제가 있거나 비어 있을 때만 쓴다.
  $('patch-search').placeholder = `${result.entries.length}개 업데이트에서 찾기`;
  let notice = '';
  if (failed && hasEntries) notice = `${result.error} 마지막으로 저장해 둔 ${label} 패치노트를 보여 줘요.`;
  else if (!failed && !hasEntries) notice = result.note || `아직 ${label} 패치노트가 없어요.`;
  $('patch-count').textContent = notice;
  $('patch-count').hidden = !notice;
}

// fresh=true(새로고침 버튼)면 5분 기억을 무시하고 바로 새로 받는다.
export async function loadPatchNotes(fresh = false) {
  const kind = patchView.kind;
  const request = ++patchView.request;
  // 처음 불러올 때만 "불러오는 중"을 보여 준다 (이미 목록이 있으면 조용히 새로 고친다)
  $('patch-count').textContent = `${(PATCH_LABEL as Record<string, string>)[kind]} 패치노트를 불러오는 중…`;
  $('patch-count').hidden = patchView.entries.length > 0;
  $('patch-skeleton').hidden = patchView.entries.length > 0; // 처음 불러오는 동안 빈 뼈대 화면을 보여 준다
  $('patch-error').hidden = true;
  let result;
  try {
    result = await window.launcher.getPatchNotes(kind, fresh);
  } catch {
    result = { ok: false, error: '알 수 없는 문제가 생겼어요.', entries: [] };
  }
  if (request !== patchView.request) return; // 그 사이에 다른 탭을 눌렀으면 옛 결과는 버린다
  drawPatchNotes(kind, result);
}

// 고른 탭 밑의 금색 칸을 그 탭 자리로 옮긴다. animate=false면 움직임 없이 바로 놓는다 (화면을 처음 열 때, 창 크기·글꼴이 바뀔 때).
export const patchTabChips = [...document.querySelectorAll<HTMLElement>('.patch-tabs .tab-chip')];
export function positionTabSlider(animate: boolean) {
  const slider = $('tab-slider');
  const chip = patchTabChips.find((item) => item.classList.contains('active'));
  if (!chip || chip.offsetWidth === 0) return; // 화면이 가려져 있으면 크기를 알 수 없다
  slider.classList.toggle('glide', animate);
  slider.style.width = `${chip.offsetWidth}px`;
  slider.style.transform = `translateX(${chip.offsetLeft}px)`;
}
window.addEventListener('resize', () => positionTabSlider(false));
document.fonts.ready.then(() => positionTabSlider(false)); // 글꼴이 늦게 불러와져 글자 폭이 바뀌어도 자리를 다시 맞춘다

patchTabChips.forEach((chip) => {
  chip.addEventListener('click', async () => {
    if (chip.dataset.patch === patchView.kind) return;
    const dir = patchTabChips.indexOf(chip) > patchTabChips.findIndex((item) => item.dataset.patch === patchView.kind) ? 'next' : 'prev';
    patchView.kind = chip.dataset.patch ?? 'mods';
    patchTabChips.forEach((other) => {
      other.classList.toggle('active', other === chip);
      other.setAttribute('aria-pressed', String(other === chip));
    });
    positionTabSlider(true);
    $('patch-instance').hidden = patchView.kind !== 'mods'; // 인스턴스 줄은 모드팩 탭에서만
    // 새 탭의 패치노트는 옛 내용이 빠져나가는 동안 미리 받기 시작한다 (빠지고 나서 받기 시작하면 빈 화면이 길어진다)
    const kind = patchView.kind;
    const request = ++patchView.request;
    const fetching = window.launcher.getPatchNotes(kind, false).catch(() => ({ ok: false, error: '알 수 없는 문제가 생겼어요.', entries: [] }));
    // 보이던 내용은 이동 방향으로 밀려 나가며 사라진 뒤에, 새 내용이 반대쪽에서 들어온다
    const split = $('patch-split');
    split.dataset.dir = dir;
    if (!split.hidden) {
      split.classList.add('leaving');
      await Promise.all(split.getAnimations().map((animation: Json) => animation.finished.catch(() => {})));
      split.classList.remove('leaving');
    }
    // 탭을 바꾸면 검색어와 고른 버전을 처음 상태로 되돌린다
    patchView.entries = [];
    patchView.selected = 0;
    patchView.query = '';
    $('patch-search').value = '';
    split.hidden = true;
    // 아직 못 받았으면 빈 뼈대를 둔다 (0.35초 안에 오면 뼈대는 보이지 않는다). "불러오는 중" 글은 띄우지 않는다(글이 생겼다 사라지며 화면이 들썩였다)
    $('patch-error').hidden = true;
    $('patch-count').hidden = true;
    $('patch-skeleton').hidden = false;
    const result = await fetching;
    if (request !== patchView.request) return; // 그 사이에 또 탭을 바꿨다
    drawPatchNotes(kind, result);
  });
});
