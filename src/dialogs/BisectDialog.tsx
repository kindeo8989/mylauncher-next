// 튕기는 모드 자동으로 찾기 창 (S). 판마다 Rust(mods/check/bisect.rs)가 모드 절반쯤을 꺼 두고, 이 창이 게임을 켠다.
// 게임이 꺼지면 Rust가 bisect:update로 결과를 알린다: 같은 이유로 튕기면 바로 다음 판, 아니면 사람에게 묻는다.
import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { bisectAnswer, bisectList, bisectRetry, bisectStop, onBisectOpen, type BisectResult, type BisectState } from '../lib/mods/bisect';
import { playInstance } from '../lib/play/playFlow';
import { inTauri } from '../lib/tauri';
import { instanceBusy, useGameRuns } from '../lib/play/gameRuns';
import { afterFade, closeDialog } from '../lib/ui';

export default function BisectDialog() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [s, setS] = useState<BisectState | null>(null);
  const [status, setStatus] = useState('');
  const [busy, setBusy] = useState(false);
  const runs = useGameRuns();

  const show = (next: BisectState) => {
    setS(next);
    setStatus(next.error ?? '');
    const d = dialog.current;
    if (!d) return;
    if (next.phase === 'done') delete d.dataset.busy;
    else d.dataset.busy = 'true'; // 찾는 중에는 창이 닫히지 않게
    if (!d.open) d.showModal();
  };

  // 다음 판이 준비되면 바로 켠다
  const launch = async (st: BisectState) => {
    const err = await playInstance(st.id);
    if (err) setStatus(err);
  };

  useEffect(() => {
    const off = onBisectOpen((next) => {
      if (!next) return;
      show(next);
      if (next.phase === 'test') void launch(next);
    });
    if (!inTauri) return off;
    const un = listen<BisectState>('bisect:update', (e) => {
      show(e.payload);
      if (e.payload.phase === 'test' && !e.payload.error) void launch(e.payload);
    });
    // 런처를 켤 때 찾다가 만 인스턴스가 있으면 이어서 할지 묻는다
    const t = setTimeout(async () => {
      const r = await bisectList();
      const first = r.list[0];
      if (!first || dialog.current?.open) return;
      show(first);
    }, 2500);
    return () => {
      off();
      clearTimeout(t);
      void un.then((f) => f());
    };
  }, []);

  const after = (r: BisectResult) => {
    if (!r.ok || !r.state) return setStatus(r.error ?? '하지 못했어요.');
    show(r.state);
    if (r.state.phase === 'test') void launch(r.state);
  };
  const answer = async (bad: boolean) => {
    if (!s) return;
    setBusy(true);
    after(await bisectAnswer(s.id, bad));
    setBusy(false);
  };
  const retry = async () => {
    if (!s) return;
    setBusy(true);
    after(await bisectRetry(s.id));
    setBusy(false);
  };
  const stop = async (disable: boolean) => {
    if (!s) return;
    setBusy(true);
    const r = await bisectStop(s.id, disable);
    if (!r.ok) {
      setBusy(false);
      return setStatus(r.error ?? '되돌리지 못했어요.');
    }
    const d = dialog.current!;
    delete d.dataset.busy; // 다 되돌렸으니 닫아도 된다
    await closeDialog(d);
    // 내용은 다 흐려진 뒤에 비운다 (바로 비우면 빈 창이 잠깐 보인다). 그 사이 다시 열렸으면 새 내용을 그대로 둔다
    afterFade(d, () => {
      setBusy(false);
      if (!d.open) setS(null);
    });
  };

  const culprit = s?.culprit;
  return (
    <dialog ref={dialog} id="bisect-dialog" className="notice-dialog crash-dialog" aria-labelledby="bisect-title">
      {s && (
        <div className="notice-dialog-body">
          <h2 id="bisect-title">{s.phase === 'done' ? (culprit ? '튕기는 모드를 찾았어요' : s.notMod ? '모드 때문이 아닌 것 같아요' : '하나로 좁히지 못했어요') : '튕기는 모드 찾는 중'}</h2>
          <p className="versions">
            {s.instance} · 모드 {s.total}개 중 후보 {s.suspects}개
            {s.phase !== 'done' && ` · ${s.round}번째 판 (남은 판 약 ${s.left}번)`}
          </p>
          {s.title && <p className="crash-again">처음 문제: {s.title}</p>}

          {s.phase === 'test' && (
            <>
              <p className="versions">
                {s.verifying ? '마지막 확인이에요. 범인으로 좁혀진 모드를 꺼 두었어요' : `이번 판에는 후보 ${s.offSuspects}개를 꺼 두었어요`}{s.off > s.offSuspects && ` (그 모드가 꼭 필요로 하는 모드까지 ${s.off}개)`}.
                {!instanceBusy(s.id, runs) && ' 게임이 켜지지 않았으면 [게임 켜기]를 눌러 주세요.'}
                {' 게임이 켜지면 평소에 문제가 나던 대로 해 보고 게임을 꺼 주세요.'}
              </p>
              {s.byCrash && <p className="crash-status">같은 이유로 튕기면 알아서 다음 판으로 넘어가요.</p>}
            </>
          )}

          {s.phase === 'ask' && (
            <p className="versions">
              {s.other ? `원래와 다른 이유로 튕겼어요: ${s.other}. 원래 문제도 났나요? 모르겠으면 [문제 없었어요]를 눌러 주세요.` : '게임이 꺼졌어요. 이번 판에도 원래 문제가 났나요?'}
            </p>
          )}

          {s.phase === 'done' && culprit && (
            <>
              <p className="crash-again">
                범인은 <b>{culprit.name}</b> 모드예요. ({culprit.file})
              </p>
              <p className="versions">
                모드는 모두 찾기 전 모양으로 되돌려요. [이 모드 끄기]를 누르면 이 모드만 꺼요.
                {s.dependents.length > 0 && ` 이 모드를 꼭 필요로 하는 ${s.dependents.slice(0, 5).join(', ')}${s.dependents.length > 5 ? ` 외 ${s.dependents.length - 5}개` : ''}도 같이 꺼져요.`}
              </p>
              {s.otherRounds > 0 && <p className="crash-status">중간에 다른 이유로 튕긴 판이 있어서 틀릴 수 있어요.</p>}
            </>
          )}
          {s.phase === 'done' && !culprit && (
            <p className="versions">
              {s.notMod
                ? '범인으로 좁혀진 모드를 꺼도 같은 문제가 났어요. 모드 때문이 아닐 수 있어요. 메모리·Java·JVM 옵션·그래픽 드라이버를 살펴 보세요. 모드는 모두 찾기 전 모양으로 되돌려요.'
                : s.candidates.length > 0
                ? `이 모드들이 서로 꼭 필요로 해서 더 나눌 수 없었어요: ${s.candidates.map((c) => c.name).join(', ')}`
                : '모든 판에서 문제가 나지 않았어요. 모드 하나 때문이 아니거나, 두 모드가 같이 있어야 나는 문제일 수 있어요.'}
            </p>
          )}

          <p className="crash-status" aria-live="polite">{status}</p>
          <div className="logout-foot">
            {s.phase === 'done' ? (
              <>
                <button type="button" className="secondary-button" disabled={busy} onClick={() => void stop(false)}>
                  원래대로 두기
                </button>
                {culprit && (
                  <button type="button" disabled={busy} onClick={() => void stop(true)}>
                    이 모드 끄기
                  </button>
                )}
              </>
            ) : (
              <>
                <button type="button" className="secondary-button" disabled={busy} onClick={() => void stop(false)}>
                  그만두고 되돌리기
                </button>
                {s.phase === 'test' && !instanceBusy(s.id, runs) && (
                  <button type="button" disabled={busy} onClick={() => void launch(s)}>
                    게임 켜기
                  </button>
                )}
                {s.phase === 'ask' && (
                  <>
                    <button type="button" className="outline-button" disabled={busy} onClick={() => void retry()}>
                      이번 판 다시
                    </button>
                    <button type="button" className="outline-button" disabled={busy} onClick={() => void answer(false)}>
                      문제 없었어요
                    </button>
                    <button type="button" disabled={busy} onClick={() => void answer(true)}>
                      문제가 났어요
                    </button>
                  </>
                )}
              </>
            )}
          </div>
        </div>
      )}
    </dialog>
  );
}
