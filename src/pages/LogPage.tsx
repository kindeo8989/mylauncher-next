import BackButton from '../components/BackButton';
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import InstanceTag from '../layout/InstanceTag';
import { addLog, clearLog, getLogLines, subscribeLog } from '../lib/logStore';
import { makeProblemReport, reportSaved } from '../lib/problemReport';
import { runNetCheck } from '../lib/statusStores';
import CrashGroupsDialog from '../dialogs/CrashGroupsDialog';

// "문제 보고" 버튼: 게임이 꺼지지 않은 문제도 보낼 수 있게. 결과는 버튼 글자로 잠깐 알려 준다.
function ReportButton() {
  const [label, setLabel] = useState('문제 보고');
  const [busy, setBusy] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  const run = async () => {
    setBusy(true);
    setLabel('만드는 중…');
    const text = await makeProblemReport();
    setBusy(false);
    setLabel(reportSaved(text) ? '저장했어요' : '만들지 못했어요');
    clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setLabel('문제 보고'), 2500);
  };
  return (
    <button className="outline-button" id="log-report" type="button" title="로그와 오류 기록을 텍스트 파일 하나로 묶어요" disabled={busy} onClick={run}>
      <span className="icon" aria-hidden="true">{""}</span>
      <span id="log-report-label">{label}</span>
    </button>
  );
}

// 로그 화면이 숨어 있을 때는 새 줄을 듣지 않는다 (게임이 켜지는 동안 숨은 화면이 500줄을 계속 다시 그려 CPU를 쓰지 않게).
// 다시 보이면 React가 다시 듣기 시작하면서 최신 줄을 읽는다.
const listenNothing = () => () => {};

export default function LogPage({ active }: { active: boolean }) {
  const lines = useSyncExternalStore(active ? subscribeLog : listenNothing, getLogLines);
  const box = useRef<HTMLPreElement>(null);
  const atBottom = useRef(true); // 맨 아래(최근 줄)를 보고 있는지. 조금(한두 줄) 떨어져 있어도 맨 아래로 본다.
  const [copyLabel, setCopyLabel] = useState('복사');
  const [netBusy, setNetBusy] = useState(false);
  const [groupsOpen, setGroupsOpen] = useState(false); // 튕김 기록 (O)
  const copyTimer = useRef<number | undefined>(undefined);
  const empty = lines.length === 0;

  // 새 줄이 들어오면, 맨 아래를 보고 있었을 때만 따라 내려간다. 위로 올려 읽는 중에는 브라우저(스크롤 고정)가 읽던 줄을 그대로 둔다.
  useLayoutEffect(() => {
    const el = box.current;
    if (el && atBottom.current) el.scrollTop = el.scrollHeight;
  }, [lines]);

  // 로그 화면을 열면 맨 아래(최근 줄)를 보여 준다
  useEffect(() => {
    const el = box.current;
    if (active && el) {
      el.scrollTop = el.scrollHeight;
      atBottom.current = true;
    }
  }, [active]);

  useEffect(() => () => window.clearTimeout(copyTimer.current), []);

  const diagnose = async () => {
    setNetBusy(true);
    addLog('연결 진단을 시작해요...');
    const result = await runNetCheck();
    if (result) {
      result.lines.forEach((line: string) => addLog(`  ${line}`));
      addLog(`연결 진단 결과: ${result.overall === 'ok' ? '모두 정상이에요.' : result.overall === 'warn' ? '일부 연결에 문제가 있어요.' : '모든 곳에 닿지 않아요.'}`);
    } else {
      addLog('연결 진단을 하지 못했어요.');
    }
    setNetBusy(false);
  };

  const onScroll = () => {
    const el = box.current;
    if (el) atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
  };

  // 로그 복사: 로그 전체를 클립보드에 넣는다. 복사는 메인 프로세스가 하고, 버튼 글자로 결과를 잠깐 알려 준다.
  const copy = async () => {
    const text = getLogLines()
      .map((l) => l.text)
      .join('\n');
    let label = '복사할 내용이 없어요';
    if (text.trim() !== '') {
      try {
        label = (await window.launcher.copyText(`${text}\n`)) ? '복사됐어요' : '복사하지 못했어요';
      } catch {
        label = '복사하지 못했어요';
      }
    }
    setCopyLabel(label);
    window.clearTimeout(copyTimer.current);
    copyTimer.current = window.setTimeout(() => setCopyLabel('복사'), 1500);
  };

  return (
    <section className="page log-page" data-page="log" hidden={!active}>
      <div className="page-head page-head-wide">
        <BackButton className="back-sq page-back" />
        <div>
          <h1>로그</h1>
          {" "}
          <InstanceTag />
        </div>
        {" "}
        <div className="page-head-actions">
          <ReportButton />
          {" "}
          <button className="outline-button" type="button" title="같은 원인으로 튕긴 것을 묶어서 봐요" onClick={() => setGroupsOpen(true)}>
            튕김 기록
          </button>
          {" "}
          {/* 연결 진단: 결과를 로그 줄로 남긴다 (문제 보고 파일에도 들어간다). 확인하는 일은 홈의 연결 알약·설정 > 정보와 같은 것을 같이 쓴다 */}
          <button className="outline-button" id="log-net" type="button" title="GitHub·Mojang·Forge·로그인·공지 서버에 접속해 보고 결과를 로그에 남겨요" disabled={netBusy} onClick={diagnose}>
            <span className="icon" aria-hidden="true">{""}</span>
            <span id="log-net-label">{netBusy ? '확인 중…' : '연결 진단'}</span>
          </button>
          {" "}
          {/* 로그가 비어 있으면 복사·지우기 버튼을 못 누르게 한다 (눌러도 아무 일이 없어서) */}
          <button className="outline-button" id="log-copy" type="button" disabled={empty} onClick={copy}>
            <span className="icon" aria-hidden="true">{""}</span>
            <span id="log-copy-label">{copyLabel}</span>
          </button>
          {" "}
          <button className="outline-button" id="log-clear" type="button" disabled={empty} onClick={clearLog}>
            <span className="icon" aria-hidden="true">{""}</span>
            지우기
          </button>
        </div>
      </div>
      {" "}
      {/* 게임 출력이 쏟아지는 칸이라 하나하나 읽어 주지 않는다 (aria-live off). 중요한 상태는 홈의 상태 줄이 알려 준다 */}
      <pre id="log" ref={box} onScroll={onScroll} aria-live="off" tabIndex={0} aria-label="로그">
        {lines.map((l) => (
          <div key={l.id}>{l.text === '' ? ' ' : l.text}</div>
        ))}
      </pre>
      <CrashGroupsDialog open={groupsOpen} onClose={() => setGroupsOpen(false)} />
    </section>
  );
}
