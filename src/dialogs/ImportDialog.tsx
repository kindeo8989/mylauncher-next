// 다른 런처에서 가져오기 창. 전체 설정·새 인스턴스 창·빈 홈·빠른 찾기가 playFlow.openImportLocal()로 열고,
// 이미 2.x를 쓰던 사람에게는 켤 때 한 번만 저절로 뜬다 (찾은 게 있을 때만, 물어본 뒤에는 다시 뜨지 않는다).
import { useEffect, useRef, useState } from 'react';
import ImportLocal, { importable, scanLocal } from '../components/ImportLocal';
import { openNewInstance } from '../lib/play/navigate';
import { inTauri, invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import { afterFade, closeDialog } from '../lib/ui';
import type { ImportCandidate } from '../pages/instances/types';

// ready: 설정 화면이 이미 끝난 상태에서 켜졌는지 (설정 화면이 떠 있던 켜기에는 묻지 않는다)
export default function ImportDialog({ ready }: { ready: boolean }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [open, setOpen] = useState(false);
  const [drawn, setDrawn] = useState(false); // 닫히며 흐려지는 동안에는 내용을 남겨 둔다 (바로 빼면 창이 쪼그라든다)
  const [seq, setSeq] = useState(0); // 열 때마다 새로 찾게 한다
  const [fromCreate, setFromCreate] = useState(false); // 새 인스턴스 창에서 열었다 → [뒤로]
  const [initial, setInitial] = useState<ImportCandidate[] | undefined>();

  const show = (found?: ImportCandidate[], viaCreate = false) => {
    setInitial(found);
    setFromCreate(viaCreate);
    setSeq((n) => n + 1);
    setOpen(true);
    setDrawn(true);
  };
  const closed = () => {
    setOpen(false);
    const d = dialog.current;
    afterFade(d, () => !d?.open && setDrawn(false)); // 그 사이 다시 열렸으면 그대로
  };

  useEffect(() => {
    const on = (e: Event) => show(undefined, (e as CustomEvent<{ back?: boolean } | null>).detail?.back);
    window.addEventListener('mylauncher:import-local', on);
    return () => window.removeEventListener('mylauncher:import-local', on);
  }, []);

  useEffect(() => {
    const d = dialog.current;
    if (!d) return;
    if (open && !d.open) d.showModal();
    if (!open && d.open) closeDialog(d);
  }, [open, seq]);

  // 켤 때 한 번: 아직 물어본 적이 없고 찾은 게 있으면 묻는다
  useEffect(() => {
    if (!ready || !inTauri) return;
    let stale = false;
    (async () => {
      const s = await invoke<{ ask: boolean }>('import_ask_status').catch(() => ({ ask: false }));
      if (stale || !s.ask) return;
      const found = await scanLocal();
      if (stale || !importable(found).length) return;
      invoke('import_mark_asked').catch(() => {});
      show(found);
    })();
    return () => {
      stale = true;
    };
  }, [ready]);

  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog imp-dialog" aria-labelledby="imp-title" onClose={closed}>
      <div className="notice-dialog-body">
        <h2 id="imp-title">다른 런처에서 가져오기</h2>
        <p className="versions">CurseForge 앱·Modrinth 앱·프리즘 런처에서 쓰던 인스턴스를 복사해서 가져와요.</p>
        {drawn && (
          <ImportLocal
            key={seq}
            initial={initial}
            skipLabel="닫기"
            onSkip={() => setOpen(false)}
            onBack={
              fromCreate
                ? () => {
                    setOpen(false);
                    openNewInstance('create');
                  }
                : undefined
            }
            onStarted={(n) => {
              setOpen(false);
              showToast(`${n}개를 가져오는 중이에요. 위쪽 ↓ 버튼에서 볼 수 있어요.`);
            }}
          />
        )}
      </div>
    </dialog>
  );
}
