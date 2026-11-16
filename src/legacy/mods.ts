import { $, makeEl } from './common';
import { play, updateFromModList, startGame } from './play';
import { settingsMeta } from './settings';

// ---- 모드 화면 ----
// 서버 모드 목록과 내 mods 폴더를 비교한 결과를 필수·자작·선택 모드로 나눠 보여 준다.
// 상태 이름과 색 종류(ok/warn/muted). 색은 CSS(theme.css 변수)에서 정한다.
const MOD_STATUS = {
  installed: ['최신', 'ok'],
  missing: ['받아야 함', 'warn'],
  update: ['업데이트 필요', 'warn'],
  changed: ['파일이 달라요', 'warn'],
};
const MOD_PENDING = {
  download: '다음 게임 시작 때 받아요',
  delete: '다음 게임 시작 때 지워요',
  'own-file': '직접 넣은 파일이라 그대로 둬요',
  overwrite: '다음 게임 시작 때 서버 내용으로 덮어써요',
  keep: '내 설정을 그대로 둬요',
};
export function formatSize(bytes) {
  return bytes >= 1024 * 1024 ? `${(bytes / 1024 / 1024).toFixed(1)}MB` : `${Math.max(1, Math.round(bytes / 1024))}KB`;
}

// 모드 화면의 현재 상태: 마지막 결과, 고른 종류, 검색어, 마지막으로 확인한 시각, 상세 칸에 고른 모드
export const modsView = { meta: {}, quiet: false, result: null, filter: 'all', query: '', checkedAt: 0, selected: null, requiredOpen: false };

// 필수 모드 묶음을 펼쳐 두었는지 기억한다 (처음에는 접힌 상태. 필수 모드는 끌 수 없고 개수가 많아서)
const REQUIRED_OPEN_KEY = 'modsRequiredExpanded';
try {
  modsView.requiredOpen = localStorage.getItem(REQUIRED_OPEN_KEY) === 'open';
} catch {
  // 못 읽으면 접힌 상태로 시작한다
}

// 필수 모드 칸을 접거나 펼친다. "필수" 탭이거나 검색 중이면 늘 펼친다 (접기 화살표도 숨김).
// 그 밖(전체 탭)에서는 사용자가 마지막으로 고른 상태를 쓴다.
const requiredForcedOpen = (searching) => searching || modsView.filter === 'required';

// 필수 모드 칸이 펼쳐지고 접힐 때 높이와 투명도를 부드럽게 바꾼다. "움직임 줄이기"나 윈도우의 동작 줄이기를 켠 사람에게는 바로 바꾼다.
let requiredAnimation = null;
let requiredTarget = false; // 애니메이션이 가는 중이면 가고 있는 쪽(true=펼침)
export const reducedMotion = () => document.documentElement.classList.contains('reduce-motion') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;

async function animateRequiredCard(open) {
  const card = $('mods-required-card');
  if (requiredAnimation) requiredAnimation.cancel(); // 접히는 중에 다시 누르면 그 자리에서 이어서 반대로 간다
  const from = card.hidden ? 0 : card.offsetHeight;
  card.hidden = false;
  const to = open ? card.scrollHeight : 0;
  const animation = card.animate(
    [
      { height: `${from}px`, opacity: open ? 0 : 1 },
      { height: `${to}px`, opacity: open ? 1 : 0 },
    ],
    { duration: 850, easing: 'cubic-bezier(0.22, 1, 0.36, 1)', fill: 'forwards' },
  );
  requiredAnimation = animation;
  requiredTarget = open;
  try {
    await animation.finished;
  } catch {
    return; // 다른 동작이 이 애니메이션을 끊었다
  }
  requiredAnimation = null;
  card.hidden = !open;
  animation.cancel();
}

function applyRequiredOpen(searching, animate = false) {
  const forced = requiredForcedOpen(searching);
  const open = modsView.requiredOpen || forced;
  const card = $('mods-required-card');
  if (animate && !reducedMotion() && open !== (requiredAnimation ? requiredTarget : !card.hidden)) {
    animateRequiredCard(open);
  } else {
    if (requiredAnimation) requiredAnimation.cancel();
    requiredAnimation = null;
    card.hidden = !open;
  }
  $('mods-required-toggle').setAttribute('aria-expanded', String(open));
  $('mods-required-head').classList.toggle('forced-open', forced);
}

// 윈도우 아이콘 글꼴의 글자 하나를 아이콘으로 만든다.
export function iconEl(glyph) {
  const el = makeEl('span', 'icon', glyph);
  el.setAttribute('aria-hidden', 'true');
  return el;
}

// 새로고침 버튼의 아이콘 돌리기. 확인이 금방 끝나도 툭 끊기지 않게, 멈출 때는 돌던 한 바퀴를 마저 돈 뒤 멈춘다.
function startSpin(button) {
  clearTimeout(button.spinTimer);
  button.classList.add('spinning');
}
function stopSpin(button) {
  const animation = button.querySelector('.icon')?.getAnimations()[0];
  // 화면에 안 보이거나 움직임을 끈 설정이면 돌고 있지 않으니 바로 뗀다
  if (!animation) {
    button.classList.remove('spinning');
    return;
  }
  const lap = animation.effect.getTiming().duration;
  const left = lap - (animation.currentTime % lap);
  button.spinTimer = setTimeout(() => button.classList.remove('spinning'), left);
}

// 줄 오른쪽의 파일 상태: 최신이면 청록 ✓ 글자, 아니면 알약
function modStatusEl(mod) {
  const [label, kind] = MOD_STATUS[mod.status] || ['알 수 없음', 'muted'];
  if (mod.status === 'installed') {
    const ok = makeEl('span', 'status-ok');
    ok.append(iconEl(''), label);
    return ok;
  }
  return makeEl('span', `chip ${kind}`, label);
}

// 모드 아이콘 칸: jar에서 읽은 로고가 있으면 그 그림, 없으면 주어진 글꼴 아이콘(자작은 별, 나머지는 상자). className은 'own' 같은 색 종류.
// 목록 줄의 모드 이름: 길어서 "…"로 잘려도 마우스를 올리면 전체 이름이 보이게
function nameEl(text) {
  const el = makeEl('div', 'mod-name', text);
  el.title = text;
  return el;
}

function modIconBox(mod, className, glyph) {
  const box = makeEl('div', `mod-icon ${className}`.trim());
  if (mod.icon) {
    const img = document.createElement('img');
    img.src = mod.icon; // 메인 프로세스가 다시 만든 작은 PNG data URL
    img.alt = '';
    img.decoding = 'async'; // 로고 수백 개를 그릴 때 화면이 멈추지 않게 따로 풀어 그린다
    box.classList.add('has-img');
    box.append(img);
  } else {
    box.append(iconEl(glyph));
  }
  return box;
}

// 모드 jar에서 읽은 정보를 목록의 모드에 합친다: 내가 적어 둔 이름·설명·제작자가 있으면 그것이 먼저고, 없는 칸만 jar의 값으로 채운다.
function applyModMeta(result) {
  if (!result || !result.ok) return;
  for (const mod of [...result.required, ...result.optional]) {
    const meta = modsView.meta[mod.fileName];
    mod.icon = (meta && meta.icon) || null;
    if (!meta) continue;
    if (mod.name === mod.id && meta.name) mod.name = meta.name;
    if (!mod.description && meta.description) {
      mod.description = meta.description;
      mod.descriptionFromJar = true; // 모드 제작자가 쓴 글이라 영어일 수 있다
    }
    if (!mod.author && meta.authors) mod.author = meta.authors;
    // 라이선스·원본 링크: 서버 목록에 적힌 값이 먼저고, 없으면 jar 안의 값을 쓴다
    if (!mod.license && meta.license) mod.license = meta.license;
    if (!mod.link && meta.url) mod.link = meta.url;
  }
}

// 목록 한 줄의 가운데: 모드 이름만 보여 준다. 설명·제작자·다음 시작 때 일어날 일은 오른쪽 상세 칸에서 보여 준다 (줄을 얇게 해서 많이 보이게).
function modMain(mod) {
  const main = makeEl('div', 'mod-main');
  main.append(nameEl(mod.name));
  return main;
}

// 줄 오른쪽의 파일 크기 (작은 회색 글자)
function modSizeEl(mod) {
  return makeEl('span', 'mod-size', mod.size ? formatSize(mod.size) : '');
}

// 필수 모드: 번호 + 이름 + 크기 + 파일 상태
function requiredRow(mod, index) {
  const row = makeEl('li', 'mod-row');
  const status = makeEl('div', 'mod-status');
  status.append(modSizeEl(mod), modStatusEl(mod));
  row.append(mod.icon ? modIconBox(mod, '', '') : makeEl('div', 'mod-index', String(index)), modMain(mod), status);
  return row;
}

// 자작 모드: 별 아이콘 + 이름 + 크기 + 파일 상태
function ownRow(mod) {
  const row = makeEl('li', 'mod-row');
  const icon = modIconBox(mod, 'own', '');
  const status = makeEl('div', 'mod-status');
  status.append(modSizeEl(mod), modStatusEl(mod));
  row.append(icon, modMain(mod), status);
  return row;
}

// 선택 모드: 상자 아이콘 + 이름 + 크기 + 켜기/끄기 스위치
function optionalRow(mod) {
  const row = makeEl('li', 'mod-row');
  const icon = modIconBox(mod, 'opt', '');
  row.append(icon, modMain(mod), modSizeEl(mod));

  const label = makeEl('label', 'switch');
  const input = document.createElement('input');
  input.type = 'checkbox';
  input.setAttribute('role', 'switch');
  input.setAttribute('aria-label', `${mod.name} 켜기`);
  input.checked = mod.enabled;
  input.addEventListener('change', async () => {
    input.disabled = true; // 저장하는 동안 또 누르지 않게 막는다
    const wanted = input.checked;
    try {
      const result = await window.launcher.setOptionalMod(mod.id, wanted);
      const updated = result.ok ? result.optional.find((m) => m.id === mod.id) : null;
      if (updated) {
        // 스위치만 바뀐 것이라 목록은 다시 그리지 않는다 (다시 그리면 모든 줄이 깜빡이고 등장 효과가 처음부터 다시 돈다)
        updateModListInPlace(result);
        input.checked = updated.enabled;
        input.disabled = false;
      } else {
        input.checked = !wanted; // 저장에 실패한 경우에도 스위치를 원래 값으로 되돌린다
        input.disabled = false;
        renderModList(result);
      }
    } catch {
      input.checked = !wanted; // 저장에 실패하면 스위치를 원래 값으로 되돌린다
      input.disabled = false;
    }
  });
  label.append(input, makeEl('span', 'slider'));
  row.append(label);
  return row;
}

// 선택 리소스팩·셰이더팩: 아이콘 + 이름(아래에 다음 시작 때 일어날 일) + 종류 + 크기 + 켜기/끄기 스위치.
const PACK_KIND = { resourcepack: ['리소스팩', '\uE91B'], shaderpack: ['셰이더팩', '\uE706'] };
function packRow(pack) {
  const row = makeEl('li', 'mod-row');
  const icon = makeEl('div', 'mod-icon opt');
  icon.append(iconEl(PACK_KIND[pack.kind][1]));
  const main = makeEl('div', 'mod-main');
  main.append(nameEl(pack.name));
  const note = makeEl('div', 'mod-desc', MOD_PENDING[pack.pending] || '');
  main.append(note);
  row.append(icon, main, makeEl('span', 'chip muted', PACK_KIND[pack.kind][0]), modSizeEl(pack));

  const label = makeEl('label', 'switch');
  const input = document.createElement('input');
  input.type = 'checkbox';
  input.setAttribute('role', 'switch');
  input.setAttribute('aria-label', `${pack.name} 켜기`);
  input.checked = pack.enabled;
  input.addEventListener('change', async () => {
    input.disabled = true; // 저장하는 동안 또 누르지 않게 막는다
    try {
      const result = await window.launcher.setOptionalPack(pack.path, input.checked);
      const updated = result.ok ? (result.optionalPacks || []).find((p) => p.path === pack.path) : null;
      if (updated) {
        // 스위치만 바뀐 것이라 목록은 다시 그리지 않고, 이 줄의 안내 글자만 바꾼다
        updateModListInPlace(result);
        input.checked = updated.enabled;
        note.textContent = MOD_PENDING[updated.pending] || '';
      } else {
        renderModList(result);
      }
    } catch {
      // 저장하지 못했으면 스위치를 원래대로 돌린다
      input.checked = pack.enabled;
    }
    input.disabled = false;
  });
  label.append(input, makeEl('span', 'slider'));
  row.append(label);
  return row;
}

// 설정 파일: 아이콘 + 파일 경로(아래에 다음 시작 때 일어날 일) + 크기 + "내 설정 유지" 스위치.
// 스위치를 켜면 다음 게임 시작 때 서버 내용으로 덮어쓰지 않는다.
function configRow(config) {
  const row = makeEl('li', 'mod-row');
  const icon = makeEl('div', 'mod-icon opt');
  icon.append(iconEl('\uE713')); // 설정 아이콘
  const main = makeEl('div', 'mod-main');
  main.append(nameEl(config.name));
  const note = makeEl('div', 'mod-desc', MOD_PENDING[config.pending] || '');
  main.append(note);
  row.append(icon, main, makeEl('span', 'chip muted', '내 설정 유지'), modSizeEl(config));

  const label = makeEl('label', 'switch');
  const input = document.createElement('input');
  input.type = 'checkbox';
  input.setAttribute('role', 'switch');
  input.setAttribute('aria-label', `${config.name} 내 설정 유지`);
  input.checked = config.protected;
  input.addEventListener('change', async () => {
    input.disabled = true; // 저장하는 동안 또 누르지 않게 막는다
    try {
      const result = await window.launcher.setProtectedConfig(config.path, input.checked);
      const updated = result.ok ? (result.configs || []).find((c) => c.path === config.path) : null;
      if (updated) {
        // 스위치만 바뀐 것이라 목록은 다시 그리지 않고, 이 줄의 안내 글자만 바꾼다
        updateModListInPlace(result);
        input.checked = updated.protected;
        note.textContent = MOD_PENDING[updated.pending] || '';
      } else {
        renderModList(result);
      }
    } catch {
      // 저장하지 못했으면 스위치를 원래대로 돌린다
      input.checked = config.protected;
    }
    input.disabled = false;
  });
  label.append(input, makeEl('span', 'slider'));
  row.append(label);
  return row;
}

// 서버 모드로 관리하지 않는 인스턴스인가 (모드를 폴더에서 직접 관리한다)
const isLocalList = (result) => Boolean(result && result.ok && result.unmanaged);

// 폴더의 모드 하나를 목록·상세 칸이 쓰는 모양으로 만든다 (jar 안에서 읽은 이름·설명·제작자·아이콘을 합친다).
function localMod(item) {
  const meta = modsView.meta[item.file] || {};
  return {
    id: `file:${item.file}`,
    fileName: item.file,
    name: meta.name || item.file.replace(/\.jar(\.disabled)?$/i, ''),
    version: meta.version || '',
    description: meta.description || '',
    descriptionFromJar: Boolean(meta.description),
    author: meta.authors || '',
    license: meta.license || '',
    link: meta.url || '',
    icon: meta.icon || null,
    size: item.size,
    enabled: item.enabled,
    local: true,
  };
}

function localMods(result) {
  return isLocalList(result) ? (result.localMods || []).map(localMod).filter(modMatches) : [];
}

// 켜기/끄기·지우기 결과를 화면에 반영한다. 파일 이름이 바뀌므로 아이콘·이름 정보도 새 이름 쪽으로 옮겨 둔다.
function applyLocalResult(result, oldFile, message) {
  if (!result || !result.ok) {
    showOthersNote((result && result.error) || '바꾸지 못했어요.');
    return;
  }
  if (result.changed && result.changed !== oldFile && modsView.meta[oldFile]) {
    modsView.meta[result.changed] = modsView.meta[oldFile];
    delete modsView.meta[oldFile];
  }
  if (result.changed) modsView.selected = `file:${result.changed}`;
  const list = document.querySelector('.mods-lists');
  const top = list ? list.scrollTop : 0;
  modsView.quiet = true; // 줄들이 다시 하나씩 떠오르지 않게
  renderModList(result);
  modsView.quiet = false;
  if (list) list.scrollTop = top;
  showOthersNote(result.localError || message);
}

function localRow(mod) {
  const row = makeSelectable(makeEl('li', mod.enabled ? 'mod-row' : 'mod-row mod-off'), mod);
  const main = makeEl('div', 'mod-main');
  main.append(nameEl(mod.name));
  const status = makeEl('div', 'mod-status');
  status.append(makeEl('span', 'mod-size', mod.version), modSizeEl(mod));

  const label = makeEl('label', 'switch');
  const input = document.createElement('input');
  input.type = 'checkbox';
  input.setAttribute('role', 'switch');
  input.setAttribute('aria-label', `${mod.name} 켜기`);
  input.checked = mod.enabled;
  input.addEventListener('change', async () => {
    input.disabled = true; // 바꾸는 동안 또 누르지 않게 막는다
    const want = input.checked;
    let result = null;
    try {
      result = await window.launcher.setModEnabled(mod.fileName, want);
    } catch {
      result = null;
    }
    if (!result || !result.ok || result.localError) input.checked = mod.enabled;
    applyLocalResult(result, mod.fileName, want ? `${mod.name}을(를) 켰어요. 다음에 게임을 켤 때부터 적용돼요.` : `${mod.name}을(를) 껐어요. 지우지 않고 파일 이름만 바꿨어요.`);
    input.disabled = false;
  });
  label.append(input, makeEl('span', 'slider'));

  const del = makeEl('button', 'icon-button');
  del.type = 'button';
  del.title = '휴지통으로 보내기';
  del.setAttribute('aria-label', `${mod.name} 지우기`);
  del.append(iconEl('\uE74D'));
  del.addEventListener('click', async (event) => {
    event.stopPropagation();
    del.disabled = true;
    let result = null;
    try {
      result = await window.launcher.deleteMod(mod.fileName);
    } catch {
      result = null;
    }
    if (!result || !result.ok || result.localError) del.disabled = false;
    applyLocalResult(result, mod.fileName, `${mod.name}을(를) 휴지통으로 보냈어요. 필요하면 휴지통에서 되돌릴 수 있어요.`);
  });
  row.append(modIconBox(mod, '', '\uE7B8'), main, status, label, del);
  return row;
}

// 직접 넣은 모드: 서버 모드와 같은 모드면(dup) 경고와 "옮기기" 버튼을 붙인다. 아니면 파일 이름만.
function otherRow(name, dup) {
  if (!dup) {
    // jar에서 읽은 정보가 있으면 아이콘 + 이름 + 버전, 없으면 파일 이름만
    const meta = modsView.meta[name];
    if (!meta || (!meta.icon && !meta.name)) return makeEl('li', 'mod-row mod-simple', name);
    const row = makeEl('li', 'mod-row');
    row.title = name; // 마우스를 올리면 파일 이름
    const main = makeEl('div', 'mod-main');
    main.append(nameEl(meta.name || name));
    const status = makeEl('div', 'mod-status');
    status.append(makeEl('span', 'mod-size', meta.version || ''));
    row.append(modIconBox({ icon: meta.icon }, '', '\uE7B8'), main, status);
    return row;
  }
  const row = makeEl('li', 'mod-row mod-dup');
  const icon = makeEl('div', 'mod-icon dup');
  icon.append(iconEl('')); // 경고 아이콘
  const main = makeEl('div', 'mod-main');
  main.append(makeEl('div', 'mod-file-name', name));
  main.append(makeEl('div', 'mod-dup-warn', `서버 모드 ${dup.serverMod}와 같은 모드예요. 두 개가 같이 있으면 게임이 튕길 수 있어요.`));
  const move = makeEl('button', 'outline-button');
  move.type = 'button';
  move.title = '게임 폴더의 mods-disabled 폴더로 옮겨요. 지우지 않아요.';
  move.append(iconEl(''), '옮기기'); // 폴더로 옮기기 아이콘
  move.addEventListener('click', async () => {
    move.disabled = true;
    let result;
    try {
      result = await window.launcher.moveDuplicateMod(name);
    } catch {
      result = null;
    }
    if (result) renderModList(result);
    else move.disabled = false;
    showOthersNote(!result ? '파일을 옮기지 못했어요.' : result.moveError || `${name}을(를) mods-disabled 폴더로 옮겼어요.`);
  });
  row.append(icon, main, move);
  return row;
}

// 직접 넣은 모드 칸의 안내 글 자리에 결과를 잠깐 보여 준다.
let othersNoteTimer = null;
function showOthersNote(text) {
  const note = $('mods-sec-others-note');
  note.textContent = text;
  note.classList.add('flash');
  clearTimeout(othersNoteTimer);
  othersNoteTimer = setTimeout(() => {
    note.classList.remove('flash');
    drawMods();
  }, 4000);
}

function fillList(listId, rows) {
  $(listId).replaceChildren(...rows);
}

// 검색어가 이름·파일 이름·설명 중 하나에 들어 있으면 보여 준다 (대소문자 무시)
function modMatches(mod) {
  const q = modsView.query.trim().toLowerCase();
  if (!q) return true;
  return [mod.name, mod.fileName, mod.description, mod.id].some((text) => text && text.toLowerCase().includes(q));
}

function relativeTime(at) {
  const minutes = Math.floor((Date.now() - at) / 60_000);
  if (minutes < 1) return '방금 전';
  if (minutes < 60) return `${minutes}분 전`;
  return `${Math.floor(minutes / 60)}시간 전`;
}

// 제목 옆 상태 알약: 서버와 같으면 청록 점, 받을 게 있으면 금색과 [모두 받기], 받는 중이면 진행 막대, 목록을 못 받았으면 빨간 점과 [다시 시도].
// 받는 중인지는 홈 플레이 바의 상태(play.js의 play)를 보고 정한다. 그래서 renderPlay()도 이 함수를 부른다.
export function drawModsPill() {
  const result = modsView.result;
  const downloading = typeof play !== 'undefined' && play.running && play.phase === 'prep';
  let kind = 'loading';
  let text = '모드 목록을 불러오는 중…';
  let button = '';
  let sub = '서버에 맞춰 자동으로 받아요';
  if (downloading) {
    kind = 'busy';
    text = play.stage || '받는 중…';
    sub = '다 받으면 목록이 새로 바뀌어요';
  } else if (result && !result.ok) {
    kind = 'error';
    text = '모드 목록을 못 받았어요';
    button = '다시 시도';
    sub = result.error;
  } else if (result) {
    const checked = `마지막 확인 ${relativeTime(modsView.checkedAt)}`;
    const toGet = [
      ...result.required.filter((mod) => mod.status !== 'installed'),
      ...result.optional.filter((mod) => mod.pending === 'download'),
      ...(result.optionalPacks || []).filter((p) => p.pending === 'download'),
    ];
    if (toGet.length === 0) {
      kind = 'ok';
      // 서버 모드로 관리하지 않는 인스턴스는 폴더에 있는 모드 수만 보여 준다
      // 직접 관리하는 인스턴스: 개수는 아래 목록 제목("설치된 모드 N개")에 있으니 여기서는 관리 방식만
      text = result.unmanaged ? '직접 관리' : `서버와 같아요 · ${result.required.length + result.optional.length}개`;
      sub = `Minecraft ${result.minecraft} · ${settingsMeta ? settingsMeta.info.forge : 'Forge 47.4.26'} · ${checked}`;
    } else {
      kind = 'new';
      const bytes = toGet.reduce((sum, mod) => sum + (mod.size || 0), 0);
      text = `받을 모드 ${toGet.length}개 · ${formatSize(bytes)}`;
      button = '모드 받기'; // 홈·인스턴스 카드와 같은 이름
      sub = `게임을 시작할 때도 자동으로 받아요 · ${checked}`;
    }
  }
  // 먼저 받아 보기를 켠 경우, 어떤 목록을 쓰는지 한 줄 덧붙인다 (시험판은 문제가 있을 수 있어서)
  if (result && result.ok && result.channel === 'preview') sub += ' · 먼저 받아 보기(시험판 목록)';
  else if (result && result.ok && result.previewMissing) sub += ' · 시험판 목록이 없어 정식 목록';
  $('mods-pill').dataset.kind = kind;
  $('mods-pill-text').textContent = text;
  $('mods-pill-fill').style.transform = `scaleX(${downloading && play.progress != null ? play.progress / 100 : 0})`;
  $('mods-pill-button').hidden = !button;
  $('mods-pill-button').textContent = button;
  // 게임이 켜져 있는 동안에는 받을 수 없다 (게임이 모드 파일을 쓰고 있다)
  $('mods-pill-button').disabled = kind === 'new' && typeof play !== 'undefined' && play.running;
  // 직접 관리하는 인스턴스: 이름·버전·모드 로더는 바로 위 인스턴스 줄에 이미 있으니 설명 줄을 비운다 (같은 말이 두 줄 겹치지 않게)
  if (isLocalList(result)) sub = '';
  // 버튼 이름에 무엇을 확인하는지 쓴다: 서버 인스턴스는 서버 모드 목록, 그 밖은 mods 폴더를 다시 읽는다
  $('mods-refresh').lastChild.textContent = isLocalList(result) ? '다시 읽기' : '서버 모드 확인';
  $('mods-sub').textContent = sub;
  $('mods-sub').hidden = !sub;
}

// [모두 받기]는 홈의 [업데이트]처럼 받기만 하고 게임은 켜지 않는다 (로그인 없이도 된다). [다시 시도]는 목록을 새로 받는다.
$('mods-pill-button').addEventListener('click', () => {
  if ($('mods-pill').dataset.kind === 'new') startGame('update');
  else loadModList(true);
});

// ---- 오른쪽 상세 칸 ----
// 줄을 누르면 그 모드를 보여 준다. 아직 아무것도 안 골랐으면 받을 모드 → 자작 모드 → 첫 필수 모드 순서로 하나를 골라 둔다.
// 지금 고른 탭에 보이는 서버 모드만 (전체 탭이면 모두). 상세 칸은 이 안에서만 고른다.
function allServerMods() {
  const result = modsView.result;
  if (!result || !result.ok) return [];
  if (isLocalList(result)) return localMods(result);
  const kinds = {
    optional: result.optional,
    own: result.required.filter((m) => m.own),
    required: result.required.filter((m) => !m.own),
  };
  if (kinds[modsView.filter]) return kinds[modsView.filter];
  // 전체 탭에서 필수 모드 칸이 접혀 있으면 필수 모드는 안 보이므로 고르지 않는다 (검색 중에는 펼쳐져 있다)
  const requiredShown = modsView.requiredOpen || modsView.query.trim() !== '';
  return [...result.optional, ...kinds.own, ...(requiredShown ? kinds.required : [])];
}

function pickDefaultMod() {
  const mods = allServerMods();
  const mod = mods.find((m) => (m.optional ? m.pending === 'download' : m.status !== 'installed')) || mods.find((m) => m.own) || mods[0];
  return mod ? mod.id : null;
}

// 고른 모드가 지금 탭에 없으면(탭을 바꿨을 때) 그 탭의 받을 모드 → 자작 모드 → 첫 모드 순서로 다시 고른다.
function drawModDetail() {
  const mods = allServerMods();
  if (!mods.some((m) => m.id === modsView.selected)) modsView.selected = pickDefaultMod();
  const mod = mods.find((m) => m.id === modsView.selected);
  $('mod-detail').hidden = !mod || modsView.filter === 'shader'; // 셰이더 탭에서는 셰이더팩 상세 칸을 대신 보여 준다
  $('mod-detail-empty').hidden = Boolean(mod) || modsView.filter === 'shader'; // 고른 모드가 없으면 빈 안내
  document.querySelectorAll('.mod-row[data-mod]').forEach((row) => row.classList.toggle('selected', row.dataset.mod === modsView.selected));
  if (!mod) return;

  const icon = $('mod-detail-icon');
  icon.className = `mod-icon ${mod.own ? 'own' : mod.optional ? 'opt' : ''}${mod.icon ? ' has-img' : ''}`;
  if (mod.icon) {
    const img = document.createElement('img');
    img.src = mod.icon;
    img.alt = '';
    icon.replaceChildren(img);
  } else {
    icon.replaceChildren(iconEl(mod.own ? '' : '')); // 자작은 별, 나머지는 상자 (목록 줄과 같은 아이콘)
  }
  $('mod-detail-name').textContent = mod.name;
  $('mod-detail-kind').textContent = mod.local
    ? `직접 관리하는 모드${mod.version ? ` · ${mod.version}` : ''}`
    : mod.own
    ? `자작${mod.author ? ` · ${mod.author} 제작` : ''}`
    : mod.optional
      ? '선택 · 내 PC에만 적용돼요'
      : '필수 · 서버와 같아야 해요';
  $('mod-detail-desc').textContent = mod.description || '설명이 아직 없어요.';
  $('mod-detail-desc-note').hidden = !mod.descriptionFromJar;
  $('mod-detail-author').textContent = !mod.own && mod.author ? `제작: ${mod.author}` : '';
  $('mod-detail-author').hidden = !$('mod-detail-author').textContent;

  // 상태 줄: 파일 상태 + 다음 게임 시작 때 일어날 일. 켜짐/꺼짐은 바로 옆 목록 줄의 스위치가 이미 보여 주므로 쓰지 않는다
  // 꺼 둔 선택 모드는 받지 않으므로 "받아야 함" 같은 파일 상태를 보여 주지 않는다.
  const state = $('mod-detail-state');
  state.replaceChildren();
  if (!mod.local && (!mod.optional || mod.enabled)) state.append(modStatusEl(mod));
  if (mod.pending) state.append(makeEl('span', 'mod-pending', MOD_PENDING[mod.pending]));
  state.hidden = state.childElementCount === 0; // 보여 줄 것이 없으면 빈 칸을 그리지 않는다

  $('mod-detail-file').textContent = mod.fileName;
  $('mod-detail-size').textContent = mod.size ? formatSize(mod.size) : '-';
  $('mod-detail-license').textContent = mod.license || '';
  $('mod-detail-license').hidden = !mod.license;
  $('mod-detail-license-label').hidden = !mod.license;
  const linkButton = $('mod-detail-link');
  linkButton.hidden = !mod.link;
  linkButton.dataset.file = mod.fileName;
  linkButton.title = mod.link || '';
  $('mod-detail-link-error').hidden = true;
}

// 줄을 누르거나(키보드는 Enter·Space) 고를 수 있게 한다. 줄 안의 스위치를 누를 때도 그 모드가 골라진다.
function makeSelectable(row, mod) {
  row.dataset.mod = mod.id;
  row.tabIndex = 0;
  row.addEventListener('click', () => {
    modsView.selected = mod.id;
    drawModDetail();
  });
  row.addEventListener('keydown', (event) => {
    if (event.target !== row || (event.key !== 'Enter' && event.key !== ' ')) return;
    event.preventDefault();
    row.click();
  });
  return row;
}

// 원본 링크는 모드 파일 이름만 메인에 보내고, 주소는 메인이 직접 찾아서 연다. 못 열면 이유를 보여 준다.
$('mod-detail-link').addEventListener('click', async () => {
  const error = $('mod-detail-link-error');
  let message = '';
  try {
    message = await window.launcher.openModLink($('mod-detail-link').dataset.file);
  } catch {
    message = '링크를 열지 못했어요.';
  }
  error.textContent = message;
  error.hidden = !message;
});

// ---- 셰이더 탭 ----
// 셰이더를 쓰려면 Oculus(셰이더 모드)와 Embeddium(Oculus가 필요로 하는 성능 모드)이 켜져 있어야 한다. 둘 다 서버 목록의 선택 모드다.
// 셰이더팩은 게임 폴더의 shaderpacks에 있는 zip(또는 압축을 푼 폴더)이고, 고른 팩은 Oculus 설정 파일에 적힌다 (main/game/shaders.js).
const SHADER_MODS = ['embeddium', 'oculus'];
export const shaderView = { data: null, detail: null, busy: false, message: '' };

const shaderMod = (id) => (modsView.result && modsView.result.ok ? modsView.result.optional.find((m) => m.id === id) : null);

function showShaderMessage(text) {
  shaderView.message = text || '';
  $('shader-message').textContent = shaderView.message;
  $('shader-message').hidden = !shaderView.message;
}

// 셰이더 사용 스위치: Oculus가 켜져 있으면 켜진 것으로 본다. 서버 목록에 Oculus가 없으면 쓸 수 없다.
// 지금 셰이더가 켜져 있는지: 서버 인스턴스는 서버 목록의 Oculus, 그 밖에는 설치된 셰이더 모드
function shaderIsOn() {
  const data = shaderView.data;
  if (data && data.managed === false) return Boolean(data.engine && data.engine.enabled);
  const oculus = shaderMod('oculus');
  return Boolean(oculus && oculus.enabled);
}

function drawShaderToggle() {
  const data = shaderView.data;
  if (data && data.managed === false) {
    const engine = data.engine;
    const local = $('shader-enabled');
    local.checked = Boolean(engine && engine.enabled);
    local.disabled = !engine || shaderView.busy || data.running;
    $('shader-toggle-desc').textContent = !engine
      ? '이 인스턴스에 셰이더 모드(Iris·Oculus·OptiFine)가 없어요. 모드 폴더에 넣으면 쓸 수 있어요.'
      : engine.enabled
        ? `${engine.kind} 모드로 셰이더를 써요. 좋은 그래픽카드가 필요해요.`
        : `${engine.kind} 모드가 꺼져 있어요. 켜면 셰이더를 쓸 수 있어요.`;
    return;
  }
  const oculus = shaderMod('oculus');
  const input = $('shader-enabled');
  input.checked = Boolean(oculus && oculus.enabled);
  input.disabled = !oculus || shaderView.busy;
  let desc = 'Oculus·Embeddium 모드를 함께 켜요. 좋은 그래픽카드가 필요해요.';
  if (!modsView.result || !modsView.result.ok) desc = '모드 목록을 불러온 뒤에 켤 수 있어요.';
  else if (!oculus) desc = '서버 모드 목록에 Oculus가 없어서 셰이더를 쓸 수 없어요.';
  else if (oculus.enabled && oculus.pending === 'download') desc = '다음 게임 시작 때 셰이더 모드를 받아요.';
  $('shader-toggle-desc').textContent = desc;
}

// 셰이더팩 한 줄: 고르기 동그라미 + 이름 + (서버/직접 추가) + 크기. "끄기" 줄은 pack이 null이다.
function shaderRow(pack, selected) {
  const row = makeEl('li', 'mod-row shader-row');
  row.tabIndex = 0;
  row.setAttribute('role', 'radio');
  row.setAttribute('aria-checked', String(selected));
  row.classList.toggle('selected', selected);
  row.append(makeEl('span', 'shader-radio'));
  const main = makeEl('div', 'mod-main');
  main.append(nameEl(pack ? pack.name : '끄기 (셰이더 없이)'));
  row.append(main);
  if (pack) {
    row.append(makeEl('span', `chip ${pack.server ? 'ok' : 'muted'}`, pack.server ? '서버' : '직접 추가'));
    row.append(makeEl('span', 'mod-size', pack.folder ? '폴더' : formatSize(pack.size)));
  } else row.classList.add('shader-off');
  row.addEventListener('click', () => chooseShader(pack ? pack.name : null));
  row.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    event.preventDefault();
    row.click();
  });
  return row;
}

// 셰이더 상세 칸. 모드 상세 칸과 같은 짜임(설명 → 상태 칸 → 표 → 버튼)으로 그린다.
// 팩을 고르지 않았을 때(끄기)도 오른쪽 칸을 비워 두지 않고, 셰이더 전체 상태(사용 여부·팩 개수·폴더)를 보여 준다.
function drawShaderDetail() {
  const data = shaderView.data;
  const pack = data && data.packs.find((p) => p.name === shaderView.detail);
  $('shader-detail').hidden = modsView.filter !== 'shader' || !data;
  if (!data) return;
  const shaderOn = shaderIsOn();
  const state = $('shader-detail-state');
  state.replaceChildren();

  if (!pack) {
    $('shader-detail-name').textContent = '셰이더 없이';
    $('shader-detail-kind').textContent = '셰이더팩을 고르지 않았어요';
    // 설명은 모드 칸처럼 한 줄로 짧게 (길면 셰이더 칸만 커져서 모드 칸과 크기가 달라진다)
    $('shader-detail-hint').textContent = '목록에서 셰이더팩을 누르면 그 팩을 써요.';
    // 셰이더 사용 켜짐/꺼짐은 바로 옆 "셰이더 사용" 스위치가 이미 보여 주므로 상태 칸에 또 쓰지 않는다
    $('shader-detail-file-label').textContent = '셰이더팩';
    $('shader-detail-file').textContent = `${data.packs.length}개`;
    $('shader-detail-size-label').textContent = '폴더';
    $('shader-detail-size').textContent = '인스턴스 폴더\\shaderpacks';
    $('shader-detail-trash').hidden = true;
    return;
  }

  const chosen = data.selected === pack.name;
  $('shader-detail-name').textContent = pack.name.replace(/\.zip$/i, '');
  $('shader-detail-kind').textContent = pack.server ? '서버가 나눠 준 셰이더팩' : '직접 추가한 셰이더팩';
  $('shader-detail-hint').textContent = chosen
    ? shaderOn
      ? '게임을 켜면 이 셰이더팩이 적용돼요.'
      : '셰이더 사용을 켜야 게임에 적용돼요.'
    : '목록에서 누르면 이 셰이더팩을 써요.';
  state.append(makeEl('span', `chip ${chosen ? 'accent' : 'muted'}`, chosen ? '고른 셰이더팩' : '고르지 않음'));
  if (chosen && !shaderOn) state.append(makeEl('span', 'chip muted', '셰이더 사용 꺼짐'));
  $('shader-detail-file-label').textContent = '파일';
  $('shader-detail-file').textContent = pack.name;
  $('shader-detail-size-label').textContent = '크기';
  $('shader-detail-size').textContent = pack.folder ? '압축을 푼 폴더' : formatSize(pack.size);
  $('shader-detail-trash').hidden = pack.server; // 서버 팩은 다음 게임 시작 때 다시 받으므로 지우지 않는다
}

function drawShaders() {
  drawShaderToggle();
  const data = shaderView.data;
  const q = modsView.query.trim().toLowerCase();
  const packs = data ? data.packs.filter((p) => !q || p.name.toLowerCase().includes(q)) : [];
  const rows = [shaderRow(null, Boolean(data) && !data.selected), ...packs.map((p) => shaderRow(p, data.selected === p.name))];
  if (data && data.packs.length === 0) {
    rows.push(makeEl('li', 'mod-row mod-simple shader-empty', '추가한 셰이더팩이 없어요. [셰이더팩 추가]로 zip 파일을 넣어 주세요.'));
  }
  fillList('shader-list', rows);
  $('shader-add').disabled = shaderView.busy || Boolean(data && data.running);
  drawShaderDetail();
}

// 메인 프로세스의 결과(셰이더팩 목록)를 받아 화면을 다시 그린다. 오류가 있으면 알려 준다.
function applyShaderResult(data, okMessage = '') {
  shaderView.data = data;
  if (data.added) shaderView.detail = data.added;
  if (!data.packs.some((p) => p.name === shaderView.detail)) shaderView.detail = data.selected;
  showShaderMessage(data.error || (data.running ? '게임이 켜져 있는 동안에는 셰이더팩을 바꿀 수 없어요.' : okMessage));
  drawShaders();
}

export async function loadShaders() {
  try {
    applyShaderResult(await window.launcher.listShaders());
  } catch {
    showShaderMessage('셰이더팩 목록을 읽지 못했어요.');
  }
}

async function chooseShader(name) {
  shaderView.detail = name;
  if (shaderView.busy || !shaderView.data || shaderView.data.selected === name) return drawShaders();
  shaderView.busy = true;
  try {
    applyShaderResult(await window.launcher.selectShader(name));
  } catch {
    showShaderMessage('셰이더팩을 고르지 못했어요.');
  } finally {
    shaderView.busy = false;
    drawShaders();
  }
}

// 셰이더 사용: 켜면 Embeddium과 Oculus를 함께 켜고, 끄면 Oculus만 끈다 (Embeddium은 셰이더 없이도 게임을 빠르게 해 줘서 그대로 둔다).
$('shader-enabled').addEventListener('change', async () => {
  const on = $('shader-enabled').checked;
  shaderView.busy = true;
  drawShaderToggle();
  // 서버 모드로 관리하지 않는 인스턴스: 셰이더 모드 파일 이름만 바꾼다 (끄면 .disabled)
  if (shaderView.data && shaderView.data.managed === false) {
    try {
      applyShaderResult(await window.launcher.setShaderEngine(on), on ? '셰이더 모드를 켰어요. 다음에 게임을 켤 때부터 적용돼요.' : '셰이더 모드를 껐어요. 지우지 않고 파일 이름만 바꿨어요.');
      loadModList(true); // 모드 목록의 켜짐·꺼짐 표시도 맞춘다
    } catch {
      showShaderMessage('셰이더 모드를 켜고 끄지 못했어요.');
    } finally {
      shaderView.busy = false;
      drawShaders();
    }
    return;
  }
  try {
    let result = null;
    for (const id of on ? SHADER_MODS : ['oculus']) {
      if (shaderMod(id) && shaderMod(id).enabled !== on) result = await window.launcher.setOptionalMod(id, on);
      if (result) renderModList(result);
    }
  } catch {
    showShaderMessage('셰이더 모드를 켜고 끄지 못했어요.');
  } finally {
    shaderView.busy = false;
    drawShaders();
  }
});

$('shader-add').addEventListener('click', async () => {
  shaderView.busy = true;
  $('shader-add').disabled = true;
  try {
    const data = await window.launcher.addShader();
    applyShaderResult(data, data.added ? `${data.added}을(를) 넣었어요. 목록에서 눌러 고르면 돼요.` : '');
  } catch {
    showShaderMessage('셰이더팩을 넣지 못했어요.');
  } finally {
    shaderView.busy = false;
    drawShaders();
  }
});

$('shader-detail-trash').addEventListener('click', async () => {
  const name = shaderView.detail;
  if (!name || shaderView.busy) return;
  shaderView.busy = true;
  try {
    applyShaderResult(await window.launcher.trashShader(name), `${name}을(를) 휴지통으로 보냈어요.`);
  } catch {
    showShaderMessage('휴지통으로 보내지 못했어요.');
  } finally {
    shaderView.busy = false;
    drawShaders();
  }
});

$('shader-open-folder').addEventListener('click', () => window.launcher.openShadersFolder());
$('shader-detail-folder').addEventListener('click', () => window.launcher.openShadersFolder());

// 섹션 하나를 보이거나 숨기고 "N개"를 적는다. 보일 줄이 하나도 없으면 섹션 전체를 숨긴다.
function showSection(sectionId, count, allowed) {
  $(sectionId).hidden = !allowed || count === 0;
  $(`${sectionId}-count`).textContent = `${count}개`;
  return allowed && count > 0;
}

// 고른 종류와 검색어에 맞게 목록을 다시 그린다.
export function drawMods() {
  const result = modsView.result;
  const filter = modsView.filter;
  const searching = modsView.query.trim() !== '';
  const listOk = Boolean(result && result.ok);
  document.querySelector('.mods-page').classList.toggle('no-stagger', searching || modsView.quiet);
  // 서버 목록이 없으면 검색칸과 종류 탭은 쓸 곳이 없다
  $('mods-search').closest('.mods-tools').hidden = !listOk;
  document.querySelector('.mods-tabs').hidden = !listOk;
  // 선택·자작·필수 탭은 서버 모드 목록이 있는 인스턴스에서만 쓴다
  const localOnly = isLocalList(result);
  document.querySelectorAll('.mods-tabs .filter-chip').forEach((chip) => {
    chip.hidden = localOnly && ['optional', 'own', 'required'].includes(chip.dataset.filter);
  });
  if (localOnly && ['optional', 'own', 'required'].includes(modsView.filter)) {
    modsView.filter = 'all';
    document.querySelectorAll('.mods-tabs .filter-chip').forEach((chip) => {
      chip.classList.toggle('active', chip.dataset.filter === 'all');
      chip.setAttribute('aria-pressed', String(chip.dataset.filter === 'all'));
    });
  }

  let anyShown = false;
  if (listOk) {
    // 자작 모드는 서버가 필수로 정한 모드 중에서 따로 모아 보여 준다.
    const own = result.required.filter((mod) => mod.own && modMatches(mod));
    const required = result.required.filter((mod) => !mod.own && modMatches(mod));
    const optional = result.optional.filter(modMatches);

    fillList(
      'mods-required',
      required.map((mod, i) => makeSelectable(requiredRow(mod, i + 1), mod)),
    );
    applyRequiredOpen(searching);
    anyShown = showSection('mods-sec-required', required.length, filter === 'all' || filter === 'required') || anyShown;

    fillList(
      'mods-own',
      own.map((mod) => makeSelectable(ownRow(mod), mod)),
    );
    anyShown = showSection('mods-sec-own', own.length, filter === 'all' || filter === 'own') || anyShown;

    fillList(
      'mods-optional',
      optional.map((mod) => makeSelectable(optionalRow(mod), mod)),
    );
    anyShown = showSection('mods-sec-optional', optional.length, filter === 'all' || filter === 'optional') || anyShown;

    const packs = (result.optionalPacks || []).filter(modMatches);
    fillList('mods-packs', packs.map(packRow));
    anyShown = showSection('mods-sec-packs', packs.length, filter === 'all' || filter === 'optional') || anyShown;

    const configs = (result.configs || []).filter((c) => !searching || c.name.toLowerCase().includes(modsView.query.trim().toLowerCase()));
    fillList('mods-configs', configs.map(configRow));
    anyShown = showSection('mods-sec-configs', configs.length, filter === 'all') || anyShown;
  } else {
    for (const id of ['mods-sec-required', 'mods-sec-own', 'mods-sec-optional', 'mods-sec-packs', 'mods-sec-configs']) $(id).hidden = true;
  }

  // 직접 넣은 모드(서버 목록에 없는 파일)는 종류 필터가 "전체"일 때만 보여 준다. 서버 목록을 못 받았을 때는 내 PC의 파일 이름만 보여 준다.
  const q = modsView.query.trim().toLowerCase();
  // 검색은 파일 이름과 jar 안의 모드 이름 둘 다 본다
  const localList = localMods(result);
  const others = ((result && result.others) || []).filter((name) => {
    const meta = modsView.meta[name];
    return !q || name.toLowerCase().includes(q) || Boolean(meta && meta.name && meta.name.toLowerCase().includes(q));
  });
  const dupByFile = new Map(((result && result.duplicates) || []).map((d) => [d.file, d]));
  // 같은 모드가 두 개인 파일을 맨 위로
  others.sort((x, y) => Number(dupByFile.has(y)) - Number(dupByFile.has(x)));
  fillList('mods-others', isLocalList(result) ? localList.map(localRow) : others.map((name) => otherRow(name, dupByFile.get(name))));
  if (!$('mods-sec-others-note').classList.contains('flash'))
    $('mods-sec-others-note').textContent = listOk
      ? '런처가 관리하지 않아요. 지우거나 바꾸지 않고 그대로 둬요.'
      : '서버 목록과 비교하지 못해서 파일 이름만 보여 줘요.';
  $('mods-sec-others-title').textContent = result && result.unmanaged ? '설치된 모드' : listOk ? '직접 넣은 모드' : '내 PC에 있는 모드 파일';
  if (result && result.unmanaged && !$('mods-sec-others-note').classList.contains('flash')) $('mods-sec-others-note').textContent = '이 인스턴스의 mods 폴더에 있는 모드예요.';
  anyShown = showSection('mods-sec-others', isLocalList(result) ? localList.length : others.length, filter === 'all') || anyShown;

  // 아무것도 안 보이면 안내를 띄운다. (목록을 못 받았을 때는 알약이 이유를 알려 주므로 따로 띄우지 않는다.)
  $('mods-empty').textContent = localOnly && !modsView.query.trim() ? '설치된 모드가 없어요. 모드 폴더 열기로 모드를 넣거나, 모드팩을 설치해 보세요.' : '찾는 모드가 없어요.';
  $('mods-empty').hidden = anyShown || !result || !listOk || filter === 'shader';
  $('mods-sec-shader').hidden = filter !== 'shader';
  if (filter === 'shader') drawShaders();
  else $('shader-detail').hidden = true;
  drawModDetail();
}

function renderModList(result) {
  updateFromModList(result); // 홈의 플레이 버튼과 사이드바 점도 같은 결과로 맞춘다
  applyModMeta(result);
  modsView.result = result;
  modsView.checkedAt = Date.now();
  $('mods-skeleton').hidden = true; // 처음 받는 동안 보이던 빈 뼈대 줄을 걷는다
  drawModsPill();
  drawMods();
}

// 선택 모드 스위치처럼 목록의 줄은 그대로이고 상태만 바뀔 때: 줄을 다시 그리지 않고 홈·알약·상세 칸만 새 결과로 맞춘다.
function updateModListInPlace(result) {
  updateFromModList(result);
  applyModMeta(result);
  modsView.result = result;
  modsView.checkedAt = Date.now();
  drawModsPill();
  drawModDetail();
}

// 두 모드 정보 묶음이 같은지 (바뀐 것이 없으면 다시 그리지 않으려고 비교한다)
function modMetaEqual(a, b) {
  const keys = Object.keys(a);
  if (keys.length !== Object.keys(b).length) return false;
  return keys.every((key) => {
    const x = a[key];
    const y = b[key];
    return (
      y && x.name === y.name && x.description === y.description && x.authors === y.authors && x.license === y.license && x.url === y.url && x.icon === y.icon && x.version === y.version
    );
  });
}

// jar 안의 이름·설명·로고를 가져온다. 바뀐 것이 있으면 true. 못 읽어도 모드 화면은 그대로 쓴다 (글자 이름과 기본 아이콘).
async function fetchModMeta() {
  try {
    const meta = await window.launcher.getModMeta();
    const next = meta && typeof meta === 'object' ? meta : {};
    const changed = !modMetaEqual(modsView.meta, next);
    modsView.meta = next;
    return changed;
  } catch {
    return false;
  }
}

let modListLoading = false;
export async function loadModList(forceRefresh) {
  if (modListLoading) return;
  modListLoading = true;
  const refreshButton = $('mods-refresh');
  refreshButton.disabled = true;
  $('nav-update').disabled = true;
  // 직접 "확인"을 눌렀을 때만 아이콘을 돌린다 (화면을 열 때 하는 조용한 확인은 돌리지 않는다)
  if (forceRefresh) startSpin(refreshButton); // 사이드바 버튼은 받기 화살표라 돌리지 않는다 (누를 수 없게 되는 것으로 확인 중임을 보인다)
  try {
    // 모드 정보(로고·설명)는 같이 가져온다. 이미 기억해 둔 것이면 금방 오니 잠깐(0.3초)만 기다려서 목록을 한 번에 그리고,
    // 처음이라 오래 걸리면 목록을 먼저 그린 뒤 도착했을 때 줄 등장 효과 없이 조용히 다시 그린다.
    const metaDone = fetchModMeta();
    const list = await window.launcher.getModList(forceRefresh);
    await Promise.race([metaDone, new Promise((resolve) => setTimeout(resolve, 300))]);
    // 화면을 열 때마다 하는 조용한 확인: 줄들이 한 줄씩 떠오르는 중에 같은 목록을 또 그리면 "두 번 불러오는" 것처럼 끊겨 보였다.
    // 그래서 목록이 그대로면 다시 그리지 않고, 바뀌었으면 떠오르기가 끝난 뒤 조용히(줄 효과 없이) 다시 그린다.
    const prev = modsView.result;
    const shown = !document.querySelector('[data-page="mods"]').hidden;
    if (list.ok) applyModMeta(list); // 그려 둔 목록에는 모드 정보(아이콘 등)가 붙어 있으니, 새 목록에도 붙여서 비교한다
    if (!forceRefresh && prev && prev.ok && list.ok && JSON.stringify(prev) === JSON.stringify(list)) {
      modsView.checkedAt = Date.now();
      drawModsPill();
    } else if (!forceRefresh && shown && prev && prev.ok) {
      const rows = [...document.querySelectorAll('.mods-page .stagger > *')];
      await Promise.all(rows.flatMap((row) => row.getAnimations()).map((animation) => animation.finished.catch(() => {})));
      modsView.quiet = true;
      renderModList(list);
      modsView.quiet = false;
    } else {
      renderModList(list);
    }
    metaDone.then((changed) => {
      if (!changed || modsView.result !== list || !list.ok) return;
      applyModMeta(list);
      modsView.quiet = true; // 줄이 하나씩 다시 나타나지 않게
      drawMods();
      modsView.quiet = false;
    });
  } catch {
    renderModList({ ok: false, error: '모드 목록을 불러오는 중 문제가 생겼어요.', others: [] });
  } finally {
    modListLoading = false;
    refreshButton.disabled = false;
    $('nav-update').disabled = false;
    stopSpin(refreshButton);
  }
}
$('mods-refresh').addEventListener('click', () => loadModList(true));
// 사이드바 아래의 새로고침: 서버 모드 목록과 런처 새 버전을 같이 확인한다 (설정까지 들어가지 않아도 되게).
// 런처 확인 결과는 홈의 알약과 설정 > 업데이트 화면에 상태로 나타난다. 못 해도 모드 확인은 그대로 한다.
$('nav-update').addEventListener('click', () => {
  window.launcher.checkUpdate().catch(() => {});
  loadModList(true);
});

// 모드 폴더 열기: 탐색기로 mods 폴더를 연다. 열지 못하면 버튼 글자로 잠깐 알려 준다.
const openFolderButton = $('mods-open-folder');
let openFolderTimer = null;
openFolderButton.addEventListener('click', async () => {
  let failed = false;
  try {
    failed = Boolean(await window.launcher.openModsFolder());
  } catch {
    failed = true;
  }
  if (!failed) return;
  const original = openFolderButton.lastChild;
  openFolderButton.lastChild.textContent = '폴더를 열지 못했어요';
  clearTimeout(openFolderTimer);
  openFolderTimer = setTimeout(() => (original.textContent = '모드 폴더 열기'), 2000);
});

// 필수 모드 접기·펼치기: 제목 줄 어디를 눌러도 된다 (키보드는 제목 버튼에서 Enter·Space). 고른 상태는 다음에 켤 때도 기억한다.
// 목록 전체를 다시 그리지 않고 이 칸만 숨기거나 보여 준다 (다시 그리면 모든 줄의 등장 효과가 처음부터 다시 돈다).
$('mods-required-head').addEventListener('click', () => {
  if (requiredForcedOpen(modsView.query.trim() !== '')) return; // 필수 탭·검색 중에는 늘 펼쳐 둔다
  modsView.requiredOpen = !modsView.requiredOpen;
  try {
    localStorage.setItem(REQUIRED_OPEN_KEY, modsView.requiredOpen ? 'open' : 'closed');
  } catch {
    // 기억하지 못해도 지금 화면에는 적용한다
  }
  $('mods-sec-required').classList.add('no-stagger'); // 펼칠 때 줄들이 하나씩 다시 나타나지 않게
  applyRequiredOpen(false, true);
  drawModDetail(); // 접어서 안 보이게 된 모드를 고르고 있었다면 상세 칸을 보이는 모드로 바꾼다
});

// 검색과 종류 필터

// 글자마다 330줄을 다시 그리면 타자가 밀려서, 입력이 0.12초 멈췄을 때 한 번만 그린다
let modsSearchTimer = null;
$('mods-search').addEventListener('input', () => {
  modsView.query = $('mods-search').value;
  clearTimeout(modsSearchTimer);
  modsSearchTimer = setTimeout(drawMods, 120);
});
document.querySelectorAll('.mods-tabs .filter-chip').forEach((chip) => {
  chip.addEventListener('click', () => {
    modsView.filter = chip.dataset.filter;
    document.querySelectorAll('.mods-tabs .filter-chip').forEach((other) => {
      other.classList.toggle('active', other === chip);
      other.setAttribute('aria-pressed', String(other === chip));
    });
    // 찾기 칸 안내 글자도 탭에 맞춘다
    const label = modsView.filter === 'shader' ? '셰이더팩 이름으로 찾기' : '모드 이름으로 찾기';
    $('mods-search').placeholder = label;
    $('mods-search').setAttribute('aria-label', label);
    drawMods();
    if (modsView.filter === 'shader') loadShaders(); // 셰이더 탭을 열 때마다 폴더를 새로 읽는다 (직접 넣거나 지운 팩 반영)
  });
});
// "마지막 확인 N분 전" 글자가 오래되지 않게 30초마다 다시 쓴다 (모드 화면이 열려 있을 때만)
setInterval(() => {
  if (!document.querySelector('[data-page="mods"]').hidden) drawModsPill();
}, 30_000);
