// 게임 폴더가 임시(Temp) 폴더 안에 있으면 켤 때 한 번 묻는다: 윈도우가 정리하면서 월드까지 지울 수 있다.
// 옮기기는 설정 > 저장 위치의 "위치 바꾸기"와 같은 기능(복사 → 확인 → 원본 지우기)을 쓴다.
import { useEffect, useRef, useState } from 'react';
import { closeDialog } from '../lib/ui';

interface Info {
  root: string;
  defaultRoot: string;
  inTemp?: boolean;
  missing?: boolean;
}

export default function TempFolderDialog({ ready }: { ready: boolean }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [info, setInfo] = useState<Info | null>(null);
  const [progress, setProgress] = useState<number | null>(null);
  const [error, setError] = useState('');
  const asked = useRef(false);

  useEffect(() => {
    if (!ready || asked.current) return;
    asked.current = true;
    window.launcher
      .getLibraryInfo()
      .then((i: Info) => {
        if (!i.inTemp || i.missing) return;
        setInfo(i);
        dialog.current?.showModal();
      })
      .catch(() => {});
  }, [ready]);
  useEffect(() => window.launcher.onLibraryProgress(({ done, total }: { done: number; total: number }) => setProgress((p) => (p === null ? p : total > 0 ? done / total : 0))), []);

  const move = async (toDefault: boolean) => {
    setError('');
    const picked = await (toDefault ? window.launcher.pickDefaultLibraryFolder() : window.launcher.pickLibraryFolder());
    if (!picked.ok) {
      if (!picked.canceled) setError(picked.error ?? '이 폴더는 쓸 수 없어요.');
      return;
    }
    setProgress(0);
    dialog.current!.dataset.busy = 'true'; // 옮기는 중에는 창이 닫히지 않게
    const r = await window.launcher.moveLibrary().catch((e: unknown) => ({ ok: false, error: String(e) }));
    delete dialog.current!.dataset.busy;
    setProgress(null);
    window.dispatchEvent(new Event('mylauncher:library-changed'));
    if (!r.ok) return setError(`${r.error} (원래 폴더는 그대로예요.)`);
    closeDialog(dialog.current!);
  };
  const moving = progress !== null;

  return (
    <dialog ref={dialog} className="notice-dialog logout-dialog" aria-labelledby="temp-title">
      <div className="notice-dialog-body">
        <h2 id="temp-title">게임 폴더를 안전한 곳으로 옮길까요?</h2>
        <p className="versions">지금 게임 폴더가 임시(Temp) 폴더 안에 있어요. 윈도우가 임시 폴더를 정리하면 월드와 모드가 지워질 수 있어요.</p>
        <p className="versions temp-path">{info ? `지금: ${info.root}\n옮길 곳: ${info.defaultRoot}` : ''}</p>
        <div className="progress" hidden={!moving}>
          <span style={{ transform: `scaleX(${progress ?? 0})` }}></span>
        </div>
        <p className="versions bad" role="alert" hidden={!error}>
          {error}
        </p>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={() => (moving ? window.launcher.cancelLibraryMove() : closeDialog(dialog.current!))}>
            {moving ? '옮기기 취소' : '나중에'}
          </button>
          <button className="secondary-button" type="button" disabled={moving} onClick={() => move(false)}>
            다른 폴더 고르기
          </button>
          <button type="button" disabled={moving} onClick={() => move(true)}>
            옮기기
          </button>
        </div>
      </div>
    </dialog>
  );
}

