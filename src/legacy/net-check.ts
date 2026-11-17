import { $, makeEl } from './common';
import { addLog } from '../lib/logStore';
import type { Json } from './types';

// ---- 연결 진단 ----
// 메인 프로세스가 런처가 쓰는 곳(GitHub, Mojang, Forge, 마이크로소프트 로그인, 공지 서버)에 접속해 본 결과를
// 세 곳에 보여 준다: 홈의 "연결 상태" 알약(점 + 펼치는 목록), 로그 화면의 "연결 진단" 버튼(로그 줄), 설정 → 정보의 연결 상태 카드.
// 확인하는 일은 하나(runNetCheck)이고, 세 곳이 같은 결과를 나눠 쓴다. 켤 때 한 번 확인하고, 그 뒤에는 누를 때만 다시 확인한다.
let netResult: Json = null;
let netPending: Json = null;

const NET_TITLES = { ok: '연결 정상', warn: '일부 연결 문제', bad: '인터넷 연결 안 됨' };

// 알약의 점 색: 모두 정상 = 초록, 일부만 문제 = 노랑, 모두 안 됨(인터넷 문제) = 빨강, 확인 중 = 회색
function drawNetPill(checking: Json) {
  const dot = $('net-dot');
  dot.classList.toggle('online', !checking && netResult !== null && netResult.overall === 'ok');
  dot.classList.toggle('warn', !checking && netResult !== null && netResult.overall === 'warn');
  dot.classList.toggle('offline', !checking && netResult !== null && netResult.overall === 'bad');
  let title = '연결 확인 중…';
  if (!checking && netResult) title = NET_TITLES[netResult.overall as keyof typeof NET_TITLES];
  else if (!checking) title = '연결 확인 못 함';
  $('net-title').textContent = title;
  // 홈의 연결 알약은 문제가 있거나 확인을 못 했을 때만 보인다 (확인 중·정상이면 숨김. 자세한 결과는 설정 > 정보와 로그 화면에 있다)
  const wrap = $('net-wrap');
  const quiet = checking || (netResult !== null && netResult.overall === 'ok');
  wrap.hidden = quiet;
  if (quiet) $('net-menu').hidden = true;
  $('net-recheck').disabled = checking;
  $('net-info-recheck').disabled = checking;
}

// 항목 목록을 칸에 그린다 (구분 없이 한 줄씩).
function fillNetList(container: Json, result: Json) {
  if (!result) {
    container.replaceChildren(makeEl('p', 'versions', '아직 확인하지 못했어요.'));
    return;
  }
  const rows = [];
  for (const [index, item] of result.items.entries()) {
    const row = makeEl('div', 'net-item');
    row.style.setProperty('--stagger-index', String(index)); // 메뉴가 열릴 때 위에서부터 하나씩 내려오는 순서 (motion.css)
    row.append(makeEl('span', `dot ${item.ok ? 'online' : 'offline'}`));
    const text = makeEl('span', 'net-text');
    text.append(makeEl('span', '', item.label));
    if (!item.ok) text.append(makeEl('span', 'net-reason', item.reason));
    row.append(text);
    if (item.ok) row.append(makeEl('span', 'net-ms', `${item.ms}ms`));
    rows.push(row);
  }
  if (result.internetDown) rows.push(makeEl('p', 'net-reason net-note', '모든 곳에 닿지 않아요. 인터넷 연결이나 방화벽을 먼저 확인해 보세요.'));
  container.replaceChildren(...rows);
}

function drawNetAll(checking: Json) {
  drawNetPill(checking);
  fillNetList($('net-list'), netResult);
  fillNetList($('net-info-list'), netResult);
  $('net-info-sub').textContent = netResult
    ? `마지막 확인: ${new Date(netResult.checkedAt).toLocaleTimeString('ko-KR', { hour: '2-digit', minute: '2-digit' })}`
    : '런처가 쓰는 곳에 접속해 볼 수 있어요';
}

// 확인을 시작한다. 이미 확인 중이면 새로 시작하지 않고 진행 중인 결과를 같이 쓴다. 결과 { ...결과, lines } 또는 null(확인 못 함)
function runNetCheck() {
  if (!netPending) {
    drawNetPill(true);
    netPending = window.launcher
      .checkConnections()
      .then((result) => {
        netResult = result;
        return result;
      })
      .catch(() => null)
      .finally(() => {
        netPending = null;
        drawNetAll(false);
      });
  }
  return netPending;
}

$('net-recheck').addEventListener('click', runNetCheck);
$('net-info-recheck').addEventListener('click', runNetCheck);

// 로그 화면의 "연결 진단" 버튼: 결과를 로그 줄로 남긴다 (문제 보고 파일에도 들어간다).
$('log-net').addEventListener('click', async () => {
  const label = $('log-net-label');
  $('log-net').disabled = true;
  label.textContent = '확인 중…';
  addLog('연결 진단을 시작해요...');
  const result = await runNetCheck();
  if (result) {
    result.lines.forEach((line: string) => addLog(`  ${line}`));
    addLog(
      `연결 진단 결과: ${result.overall === 'ok' ? '모두 정상이에요.' : result.overall === 'warn' ? '일부 연결에 문제가 있어요.' : '모든 곳에 닿지 않아요.'}`,
    );
  } else {
    addLog('연결 진단을 하지 못했어요.');
  }
  label.textContent = '연결 진단';
  $('log-net').disabled = false;
});

// 시작할 때 한 번 (src/legacy/index.ts가 모든 파일을 불러온 뒤에 부른다)
export function startNetCheck() {
  drawNetAll(false);
  runNetCheck();
}
