// 런처 업데이트 뒤 한 번 뜨는 "같은 파일 합치기" 권유 창. 언제 띄울지는 lib/play/playFlow.ts offerDedup이 정한다.
// [정리하기]는 설정 › 저장 공간의 [정리하기]와 같은 일(Rust dedup_run)을 한다. 어느 쪽을 눌러도 다시 묻지 않는다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { formatBytes } from '../lib/format';
import { dedupOfferRequests } from '../lib/play/playDialogs';
import { invoke } from '../lib/tauri';
import { closeDialog } from '../lib/ui';

interface DedupRun {
  ok: boolean;
  error?: string;
  linked?: number;
  saved?: number;
  skippedCount?: number;
}

export default function DedupOfferDialog() {
  const request = useSyncExternalStore(dedupOfferRequests.subscribe, dedupOfferRequests.get);
  const dialog = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState('');
  const data = request.data;

  useEffect(() => {
    if (!request.seq) return;
    setResult('');
    dialog.current?.showModal();
  }, [request.seq]);

  const run = async () => {
    setBusy(true);
    dialog.current!.dataset.busy = 'true'; // 정리하는 중에는 창이 닫히지 않게
    try {
      const r = await invoke<DedupRun>('dedup_run');
      if (!r.ok) setResult(r.error ?? '정리하지 못했어요. 설정 › 저장 공간에서 다시 해 볼 수 있어요.');
      else {
        const skipped = r.skippedCount ? ` (${r.skippedCount}개는 건너뛰었어요)` : '';
        setResult(r.linked ? `${formatBytes(r.saved ?? 0)}를 아꼈어요${skipped}` : `합칠 파일이 없었어요${skipped}`);
      }
    } catch {
      setResult('정리하지 못했어요. 설정 › 저장 공간에서 다시 해 볼 수 있어요.');
    } finally {
      delete dialog.current!.dataset.busy;
      setBusy(false);
    }
  };

  return (
    <dialog ref={dialog} id="dedup-offer-dialog" className="notice-dialog logout-dialog" aria-labelledby="dedup-offer-title">
      <div className="notice-dialog-body">
        <h2 id="dedup-offer-title">같은 모드를 한 벌로 합칠까요?</h2>
        <p className="versions">
          {data ? `여러 인스턴스에 똑같은 모드·팩 파일이 있어요. 합치면 ${formatBytes(data.bytes)}를 아낄 수 있어요 (파일 ${data.files}개).` : ''}
        </p>
        <p className="versions">인스턴스 폴더 모양은 그대로이고, 게임도 똑같이 켜져요. 나중에 설정 › 저장 공간에서도 할 수 있어요.</p>
        {result && (
          <p className="versions" role="status">
            {result}
          </p>
        )}
        <div className="logout-foot">
          {result ? (
            <button type="button" onClick={() => closeDialog(dialog.current!)}>
              확인
            </button>
          ) : (
            <>
              <button type="button" className="secondary-button" disabled={busy} onClick={() => closeDialog(dialog.current!)}>
                나중에
              </button>
              <button type="button" disabled={busy} onClick={run}>
                {busy ? '정리하는 중…' : '정리하기'}
              </button>
            </>
          )}
        </div>
      </div>
    </dialog>
  );
}
