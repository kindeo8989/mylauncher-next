// 비정상 종료 안내 창: 게임이 오류로 꺼지면 메인이 알려 주고, 오류 보고서 열기·복사와 문제 보고 파일 만들기를 도와준다.
// 오류 기록에서 찾은 흔한 원인(자동 분석, 틀릴 수 있다)도 보여 준다. 글자는 모두 React가 그려서 HTML로 들어가지 않는다.
import { useEffect, useRef, useState } from 'react';
import { makeProblemReport, reportSaved } from '../lib/problemReport';
import { closeDialog } from '../lib/ui';
import { openInstanceManage, openRestoreServer, playInstance, selectInstance, startGame } from '../lib/play/playFlow';
import { josa } from '../lib/josa';
import { invoke } from '../lib/tauri';
import { startBisect } from '../lib/mods/bisect';
import type { CrashCause, CrashGroup } from '../bridge/types';

// 튕김 알림(game:crashed)의 모양은 bridge/types.ts의 GameCrash. 아래는 화면이 쓰려고 다듬은 값이다.
interface Crash {
  id: string; // 튕긴 인스턴스
  group: CrashGroup | null;
  server: boolean; // 튕긴 인스턴스가 RPG 서버 인스턴스
  code: number | null;
  hasReport: boolean;
  causes: CrashCause[];
}

export default function CrashDialog() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [crash, setCrash] = useState<Crash>({ id: '', group: null, server: false, code: null, hasReport: false, causes: [] });
  const [saved, setSaved] = useState(false); // 문제 보고 파일이 저장되어 있으면 "폴더 열기", 아니면 "만들기"
  const [status, setStatus] = useState('');
  const [busy, setBusy] = useState(false);

  useEffect(
    () =>
      window.launcher.onGameCrashed(({ code, crashReport, reportSaved: savedFile, causes, server, id, group }) => {
        setCrash({
          id: typeof id === 'string' ? id : '',
          group: group && typeof group.count === 'number' ? { fp: typeof group.fp === 'string' ? group.fp : '', title: typeof group.title === 'string' ? group.title : '', count: group.count, fixes: Array.isArray(group.fixes) ? group.fixes.map(String) : [], mods: Array.isArray(group.mods) ? group.mods : [] } : null,
          server: server === true,
          code,
          hasReport: Boolean(crashReport),
          causes: Array.isArray(causes) ? causes.map((c) => ({ id: String(c.id), title: String(c.title), advice: String(c.advice) })) : [],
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

  // [이 모드 끄고 다시 시작] (O): 그 jar만 .disabled로 바꾸고 같은 인스턴스를 다시 켠다
  const disableAndRetry = async (m: { file: string; name: string }) => {
    setBusy(true);
    const r = await invoke<{ ok: boolean; error?: string }>('crash_disable_mod', { id: crash.id, file: m.file }).catch(() => ({ ok: false, error: '끄지 못했어요.' }));
    setBusy(false);
    if (!r.ok) return setStatus(r.error ?? '끄지 못했어요.');
    await closeDialog(dialog.current!);
    const err = await playInstance(crash.id);
    if (err) setStatus(err);
  };
  // [튕기는 모드 찾기] (S): 모드를 절반씩 꺼 가며 여러 번 켜서 범인을 찾는다 (dialogs/BisectDialog)
  const findCulprit = async () => {
    setBusy(true);
    setStatus('모드 정보를 읽는 중…');
    const err = await startBisect(crash.id, crash.group?.fp || null, crash.group?.title ?? '');
    setBusy(false);
    if (err) return setStatus(err);
    setStatus('');
    await closeDialog(dialog.current!);
  };
  // 원인을 찾지 못했을 때도 다음에 해 볼 것을 바로 누를 수 있게: 게임 파일 고치기 / 메모리·Java 설정
  const openSettings = async (part: string) => {
    await closeDialog(dialog.current!);
    void openInstanceManage(crash.id, `settings:${part}`);
  };
  const repair = async () => {
    setBusy(true);
    const err = await selectInstance(crash.id);
    setBusy(false);
    if (err) return setStatus(err);
    await closeDialog(dialog.current!);
    void startGame('verify');
  };
  const g = crash.group;
  const has = (id: string) => crash.causes.some((c) => c.id === id);
  const unknown = crash.causes.length === 0;

  return (
    <dialog ref={dialog} id="crash-dialog" className="notice-dialog crash-dialog" aria-labelledby="crash-title">
      <div className="notice-dialog-body">
        <h2 id="crash-title">게임이 비정상으로 종료됐어요</h2>
        <p className="versions" id="crash-desc">
          {crash.hasReport ? `오류 보고서가 만들어졌어요. (${codeText})` : `오류 보고서는 없어요. 대신 게임 로그를 볼 수 있어요. (${codeText})`}
        </p>
        {g && g.count > 1 && (
          <p className="crash-again">
            전에도 같은 이유로 튕겼어요 (이번까지 {g.count}번).
            {g.fixes[0] && ` 그때는 ${josa(`'${g.fixes[0]}'`, '으로/로')} 해결됐어요.`}
          </p>
        )}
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
        {unknown && <p className="versions">원인을 찾지 못했어요. 아래에서 하나씩 해 보세요: 게임 파일 고치기 → 메모리 늘리기 → 튕기는 모드 찾기.</p>}
        <div className="crash-actions">
          {crash.id && (unknown || has('missing-mod')) && (
            <button className="outline-button" type="button" disabled={busy} title="깨진 파일만 다시 받아요. 모드·월드는 그대로 둬요" onClick={() => void repair()}>
              게임 파일 고치기
            </button>
          )}
          {crash.id && (unknown || has('memory')) && (
            <button className="outline-button" type="button" onClick={() => void openSettings('memory')}>
              메모리 설정
            </button>
          )}
          {crash.id && has('java-version') && (
            <button className="outline-button" type="button" onClick={() => void openSettings('java')}>
              Java 설정
            </button>
          )}
          <button className="outline-button" id="crash-open" type="button" onClick={open}>
            <span className="icon" aria-hidden="true">{''}</span>
            <span id="crash-open-label">{crash.hasReport ? '오류 보고서 열기' : '게임 로그 열기'}</span>
          </button>
          {!crash.server &&
            crash.id &&
            g?.mods.map((m) => (
              <button key={m.file} className="outline-button" type="button" disabled={busy} title={m.file} onClick={() => void disableAndRetry(m)}>
                {m.name} 끄고 다시 시작
              </button>
            ))}
          {!crash.server && crash.id && (
            <button className="outline-button" type="button" disabled={busy} title="모드를 절반씩 꺼 가며 여러 번 켜서 문제를 일으키는 모드를 찾아요" onClick={() => void findCulprit()}>
              튕기는 모드 찾기
            </button>
          )}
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
