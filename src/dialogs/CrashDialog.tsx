// 비정상 종료 안내 창: 게임이 오류로 꺼지면 메인이 알려 주고, 오류 보고서 열기·복사와 문제 보고 파일 만들기를 도와준다.
// 오류 기록에서 찾은 흔한 원인(자동 분석, 틀릴 수 있다)도 보여 준다. 글자는 모두 React가 그려서 HTML로 들어가지 않는다.
import { useEffect, useRef, useState } from 'react';
import { makeProblemReport, reportSaved } from '../lib/problemReport';
import { closeDialog } from '../lib/ui';
import { openRestoreServer } from '../lib/playFlow';

interface Cause {
  id: string;
  title: string;
  advice: string;
}
interface Crash {
  server: boolean; // 튕긴 인스턴스가 RPG 서버 인스턴스
  code: number | null;
  hasReport: boolean;
  causes: Cause[];
}

export default function CrashDialog() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [crash, setCrash] = useState<Crash>({ server: false, code: null, hasReport: false, causes: [] });
  const [saved, setSaved] = useState(false); // 문제 보고 파일이 저장되어 있으면 "폴더 열기", 아니면 "만들기"
  const [status, setStatus] = useState('');
  const [busy, setBusy] = useState(false);

  useEffect(
    () =>
      window.launcher.onGameCrashed(({ code, crashReport, reportSaved: savedFile, causes, server }) => {
        setCrash({
          server: server === true,
          code,
          hasReport: Boolean(crashReport),
          causes: Array.isArray(causes) ? causes.map((c: Cause) => ({ id: String(c.id), title: String(c.title), advice: String(c.advice) })) : [],
        });
        setSaved(savedFile === true);
        setStatus('');
        if (!dialog.current?.open) dialog.current?.showModal();
      }),
    [],
  );

  const codeText = crash.code === null ? '게임을 실행하지 못했어요' : `종료 코드 ${crash.code}`;
  const open = async () => {
    const error = await window.launcher.openCrashReport();
    setStatus(error ? error : '');
  };
  const copy = async () => {
    const ok = await window.launcher.copyCrashReport();
    setStatus(ok ? '복사했어요. 디스코드 등에 붙여 넣을 수 있어요.' : '복사할 내용이 없어요.');
  };
  const report = async () => {
    setBusy(true);
    if (saved) {
      const error = await window.launcher.showProblemReport().catch(() => '폴더를 열지 못했어요.');
      setStatus(error || '탐색기에서 보고 파일을 열었어요.');
    } else {
      setStatus('만드는 중…');
      const text = await makeProblemReport();
      setStatus(text);
      setSaved(reportSaved(text));
    }
    setBusy(false);
  };

  return (
    <dialog ref={dialog} id="crash-dialog" className="notice-dialog crash-dialog" aria-labelledby="crash-title">
      <div className="notice-dialog-body">
        <h2 id="crash-title">게임이 비정상으로 종료됐어요</h2>
        <p className="versions" id="crash-desc">
          {crash.hasReport ? `오류 보고서가 만들어졌어요. (${codeText})` : `오류 보고서는 없어요. 대신 게임 로그를 볼 수 있어요. (${codeText})`}
        </p>
        {/* 오류 기록에서 찾은 흔한 원인 (자동 분석, 틀릴 수 있다). 찾은 게 없으면 숨긴다. */}
        <div className="crash-causes" id="crash-causes" hidden={crash.causes.length === 0}>
          {crash.causes.length > 0 && <p className="crash-causes-head">가능성이 높은 원인 (자동 분석이라 틀릴 수 있어요)</p>}
          {crash.causes.map((cause, index) => (
            <div className="crash-cause" key={index}>
              <b>{cause.title}</b>
              <span>{cause.advice}</span>
            </div>
          ))}
        </div>
        <div className="crash-actions">
          <button className="outline-button" id="crash-open" type="button" onClick={open}>
            <span className="icon" aria-hidden="true">{''}</span>
            <span id="crash-open-label">{crash.hasReport ? '오류 보고서 열기' : '게임 로그 열기'}</span>
          </button>
          <button className="outline-button" id="crash-copy" type="button" onClick={copy}>
            <span className="icon" aria-hidden="true">{''}</span>
            <span id="crash-copy-label">{crash.hasReport ? '오류 보고서 복사' : '게임 로그 복사'}</span>
          </button>
        </div>
        <p className="crash-hint" id="crash-hint">
          <b>문제 보고 파일</b>
          {saved
            ? '을 저장해 뒀어요. 친구나 관리자에게 이 파일을 보내 주세요. 로그와 오류 기록이 파일 하나에 들어 있어요.'
            : '을 저장하지 못했어요. 아래 버튼으로 다시 만들어 친구나 관리자에게 보내 주세요.'}
        </p>
        <p className="crash-status" id="crash-status" aria-live="polite">{status}</p>
        <div className="logout-foot">
          <button className="secondary-button" id="crash-close" type="button" onClick={() => closeDialog(dialog.current!)}>닫기</button>
          {crash.server && crash.causes.some((c) => c.id === 'duplicate' || c.id === 'missing-mod') && (
            <button className="outline-button" type="button" onClick={async () => {
              await closeDialog(dialog.current!);
              openRestoreServer();
            }}>
              서버 기준으로 되돌리기
            </button>
          )}
          <button id="crash-report" type="button" disabled={busy} onClick={report}>{saved ? '보고 파일 폴더 열기' : '보고 파일 만들기'}</button>
        </div>
      </div>
    </dialog>
  );
}
