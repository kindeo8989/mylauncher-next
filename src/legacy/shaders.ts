// 모드 화면의 셰이더 탭 (mods.ts에서 떼어 냄). 탭을 그리는 것은 mods.ts의 drawMods()가 drawShaders()를 불러서 한다.
// 이 파일은 불러올 때 버튼에 동작만 붙이고, mods.ts의 값은 함수 안에서만 읽는다 (서로 불러 쓰므로 불리는 도중에 읽으면 안 된다).
import { $, makeEl } from './common';
import type { Json } from './types';
import { formatSize } from '../lib/format';
import { modsView, nameEl, fillList, loadModList, renderModList } from './mods';

// ---- 셰이더 탭 ----
// 셰이더를 쓰려면 Oculus(셰이더 모드)와 Embeddium(Oculus가 필요로 하는 성능 모드)이 켜져 있어야 한다. 둘 다 서버 목록의 선택 모드다.
// 셰이더팩은 게임 폴더의 shaderpacks에 있는 zip(또는 압축을 푼 폴더)이고, 고른 팩은 Oculus 설정 파일에 적힌다 (Rust mods/shaders.rs).
const SHADER_MODS = ['embeddium', 'oculus'];
export const shaderView: { data: Json; detail: string | null; busy: boolean; message: string } = { data: null, detail: null, busy: false, message: '' };

const shaderMod = (id: string) => (modsView.result && modsView.result.ok ? modsView.result.optional.find((m: Json) => m.id === id) : null);

function showShaderMessage(text: string) {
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
function shaderRow(pack: Json, selected: Json) {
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
  const pack = data && data.packs.find((p: Json) => p.name === shaderView.detail);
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

export function drawShaders() {
  drawShaderToggle();
  const data = shaderView.data;
  const q = modsView.query.trim().toLowerCase();
  const packs = data ? data.packs.filter((p: Json) => !q || p.name.toLowerCase().includes(q)) : [];
  const rows = [shaderRow(null, Boolean(data) && !data.selected), ...packs.map((p: Json) => shaderRow(p, data.selected === p.name))];
  if (data && data.packs.length === 0) {
    rows.push(makeEl('li', 'mod-row mod-simple shader-empty', '추가한 셰이더팩이 없어요. [셰이더팩 추가]로 zip 파일을 넣어 주세요.'));
  }
  fillList('shader-list', rows);
  $('shader-add').disabled = shaderView.busy || Boolean(data && data.running);
  drawShaderDetail();
}

// 메인 프로세스의 결과(셰이더팩 목록)를 받아 화면을 다시 그린다. 오류가 있으면 알려 준다.
function applyShaderResult(data: Json, okMessage = '') {
  shaderView.data = data;
  if (data.added) shaderView.detail = data.added;
  if (!data.packs.some((p: Json) => p.name === shaderView.detail)) shaderView.detail = data.selected;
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

async function chooseShader(name: string) {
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
