// 서버 켜기 전에 뜨는 두 창: 여러 개 켜기 경고, Minecraft EULA 동의. 흐름은 lib/play/serverFlow.ts의 requestStart가 정한다.
// 취소·× ·Esc면 아무것도 쓰지 않는다 (EULA는 [동의하고 시작]을 눌렀을 때만 기록된다).
import { useEffect, useRef, useState } from 'react';
import { invoke } from '../../lib/tauri';
import type { EulaAsk, MultiAsk } from '../../lib/play/serverFlow';
import { closeDialog } from '../../lib/ui';

// 두 창 모두: 이벤트로 질문을 받고, 닫히면 한 번만 답한다
function useAsk<T extends { resolve: (ok: boolean) => void }>(event: string) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [ask, setAsk] = useState<T | null>(null);
  const answered = useRef(true);
  useEffect(() => {
    const open = (e: Event) => {
      setAsk((e as CustomEvent<T>).detail);
      answered.current = false;
      requestAnimationFrame(() => {
        if (!dialog.current?.open) dialog.current?.showModal();
      });
    };
    window.addEventListener(event, open);
    return () => window.removeEventListener(event, open);
  }, [event]);
  const answer = (ok: boolean) => {
    if (answered.current) return;
    answered.current = true;
    ask?.resolve(ok);
  };
  const finish = async (ok: boolean) => {
    answer(ok);
    if (dialog.current?.open) await closeDialog(dialog.current);
  };
  return { dialog, ask, answer, finish };
}

export function MultiRunDialog() {
  const { dialog, ask, answer, finish } = useAsk<MultiAsk>('mylauncher:server-multi');
  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog" aria-labelledby="sv-multi-title" onClose={() => answer(false)}>
      <div className="notice-dialog-body">
        <h2 id="sv-multi-title">서버 여러 개 켜기</h2>
        {ask && (
          <>
            <p className="versions">
              이미 켜진 서버가 {ask.running.length}개 있어요: {ask.running.join(', ')}. 하나 더 켜면 PC가 느려지거나 게임이 끊길 수 있어요.
            </p>
            <p className={`versions${ask.tooMuch ? ' bad' : ''}`} role={ask.tooMuch ? 'alert' : undefined}>
              서버들이 쓸 메모리 합 {ask.sumGb}GB / 이 PC 메모리 {ask.totalGb}GB{ask.tooMuch ? ' · 메모리가 모자랄 수 있어요' : ''}
            </p>
          </>
        )}
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => finish(false)}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" onClick={() => finish(true)}>
            그래도 켜기
          </button>
        </div>
      </div>
    </dialog>
  );
}

export function EulaDialog() {
  const { dialog, ask, answer, finish } = useAsk<EulaAsk>('mylauncher:server-eula');
  const [agree, setAgree] = useState(false);
  useEffect(() => {
    if (ask) setAgree(false);
  }, [ask]);
  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog" aria-labelledby="sv-eula-title" onClose={() => answer(false)}>
      <div className="notice-dialog-body">
        <h2 id="sv-eula-title">Minecraft EULA 동의</h2>
        <p className="sv-eula-warn" role="note">
          <span className="icon" aria-hidden="true">
            {''}
          </span>
          Minecraft EULA 동의가 필요해요
        </p>
        <p className="versions">서버를 시작하려면 Minecraft 최종 사용자 사용권 계약(EULA)에 동의해야 해요. 동의하면 Mojang의 EULA를 읽고 동의한 것으로 봐요.</p>
        <p>
          <button type="button" className="link-button" onClick={() => invoke('server_open_eula')}>
            EULA 전체 읽기
          </button>
        </p>
        <label className="sv-eula-check">
          <input type="checkbox" checked={agree} onChange={(e) => setAgree(e.target.checked)} />
          <span>Minecraft EULA를 읽었고 동의합니다</span>
        </label>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => finish(false)}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" disabled={!agree} onClick={() => finish(true)}>
            동의하고 시작
          </button>
        </div>
      </div>
    </dialog>
  );
}
