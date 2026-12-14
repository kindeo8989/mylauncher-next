// 모드팩 첫 시작 메모리 창: 모드팩을 받고 처음 [플레이]를 누르면, 게임을 켜기 전에 메모리를 정하게 한 번만 묻는다.
// 받을 게 있어도 받기 전에 띄운다 (오래 기다린 뒤에 뜨지 않게). 정한 값은 이 인스턴스만의 메모리로 저장하고 다시 묻지 않는다.
// 닫기(×·Esc)는 시작을 취소하고, 다음에 다시 묻는다. 언제 띄울지는 lib/play/playFlow.ts의 startGame이 정한다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import RamSlider from '../components/RamSlider';
import { formatRam } from '../lib/format';
import { firstRamRequests } from '../lib/play/playDialogs';
import { getPlayActions } from '../lib/play/playStore';
import { invoke } from '../lib/tauri';
import { closeDialog } from '../lib/ui';

export default function FirstRamDialog() {
  const request = useSyncExternalStore(firstRamRequests.subscribe, firstRamRequests.get);
  const dialog = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [value, setValue] = useState(0);
  const advice = request.data;

  useEffect(() => {
    if (!request.seq || !advice) return;
    setValue(advice.target);
    setBusy(false);
    dialog.current?.showModal();
  }, [request.seq, advice]);

  const start = async (mb: number) => {
    if (!advice) return;
    setBusy(true);
    try {
      await invoke('instance_ram_answer', { id: advice.instanceId, maxRam: mb });
      getPlayActions().applyInstanceInfo(await window.launcher.getSettings());
    } catch {
      // 저장하지 못하면 지금 설정 그대로 시작한다 (다음에 다시 묻는다)
    }
    await closeDialog(dialog.current!);
    getPlayActions().launch('play');
  };

  const why = advice ? (advice.estimated ? `모드 ${advice.modCount}개 기준 추정값이에요.` : '모드팩이 알려 준 권장값이에요.') : '';
  const limit = advice?.limited ? ` 이 PC에서는 ${formatRam(advice.range.ceiling)}까지 올릴 수 있어요.` : '';

  return (
    <dialog ref={dialog} id="first-ram-dialog" className="notice-dialog inst-dialog fr-dialog" aria-labelledby="first-ram-title">
      <div className="notice-dialog-body">
        <h2 id="first-ram-title">{advice ? `'${advice.name}'에 줄 메모리를 정해요` : ''}</h2>
        <p className="versions">
          {advice ? `추천 ${formatRam(advice.target)} · ${why}${limit} 모드가 많은 모드팩은 메모리가 모자라면 느려지거나 튕겨요. 이 창은 처음 한 번만 떠요. 나중에 인스턴스 설정에서 바꿀 수 있어요.` : ''}
        </p>
        {advice && (
          <p className="fr-value" role="status" aria-live="polite">
            선택한 메모리 <b>{formatRam(value)}</b>
            {value === advice.target && <span> · 추천값</span>}
          </p>
        )}
        {advice && <RamSlider label="이 모드팩에 줄 메모리" range={advice.range} value={value} onInput={setValue} onCommit={setValue} />}
        <div className="logout-foot">
          <button className="secondary-button" type="button" disabled={busy} onClick={() => closeDialog(dialog.current!)}>
            취소
          </button>
          <button className="secondary-button" type="button" disabled={busy || !advice} onClick={() => advice && start(value)}>
            {advice ? `이대로 시작 (${formatRam(value)})` : ''}
          </button>
          <button className="outline-button inst-primary" type="button" disabled={busy || !advice} onClick={() => advice && start(advice.target)}>
            {advice ? `추천값(${formatRam(advice.target)})으로 시작` : ''}
          </button>
        </div>
      </div>
    </dialog>
  );
}
