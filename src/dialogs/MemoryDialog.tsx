// 메모리 안내 창: 최대 메모리가 모드팩 권장값보다 작을 때 게임을 켜기 전에 묻는다.
// "그대로 시작"을 고르면 런처를 끌 때까지 같은 권장값으로는 다시 묻지 않는다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { formatRam } from '../lib/format';
import { memoryRequests } from '../lib/play/playDialogs';
import { getPlayActions } from '../lib/play/playStore';
import { fillSettings } from '../lib/settings/settingsStore';
import { closeDialog } from '../lib/ui';

export default function MemoryDialog() {
  const request = useSyncExternalStore(memoryRequests.subscribe, memoryRequests.get);
  const dialog = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const advice = request.data;

  useEffect(() => {
    if (request.seq) dialog.current?.showModal();
  }, [request.seq]);

  const keep = async () => {
    if (!advice) return;
    getPlayActions().skipMemoryAdvice(advice.recommended);
    await closeDialog(dialog.current!);
    getPlayActions().launch('play');
  };
  const apply = async () => {
    if (!advice) return;
    setBusy(true);
    try {
      if (advice.instanceId) {
        // 모드팩 인스턴스(또는 메모리를 따로 정한 인스턴스): 이 인스턴스의 메모리만 바꾼다
        await window.launcher.setInstanceMaxRam(advice.instanceId, advice.target);
        getPlayActions().applyInstanceInfo(await window.launcher.getSettings());
      } else fillSettings(await window.launcher.setSettings({ maxRam: advice.target }));
    } catch {
      // 저장하지 못하면 지금 설정 그대로 시작한다
    }
    setBusy(false);
    await closeDialog(dialog.current!);
    getPlayActions().launch('play');
  };

  const base = advice ? `모드팩 권장 메모리는 ${formatRam(advice.recommended)}인데, 지금 최대 메모리는 ${formatRam(advice.current)}예요.` : '';
  const desc = advice
    ? advice.limited
      ? `${base} 이 PC에서는 ${formatRam(advice.target)}까지 올릴 수 있어요. 부족하면 게임이 느려지거나 튕길 수 있어요.`
      : `${base} 부족하면 게임이 느려지거나 튕길 수 있어요.`
    : '';

  return (
    <dialog ref={dialog} id="memory-dialog" className="notice-dialog logout-dialog" aria-labelledby="memory-title">
      <div className="notice-dialog-body">
        <h2 id="memory-title">메모리가 부족할 수 있어요</h2>
        <p className="versions" id="memory-desc">{desc}</p>
        <div className="logout-foot">
          <button className="secondary-button" id="memory-keep" type="button" onClick={keep}>그대로 시작</button>
          <button id="memory-apply" type="button" disabled={busy} onClick={apply}>{advice ? `${formatRam(advice.target)}로 바꾸고 시작` : ''}</button>
        </div>
      </div>
    </dialog>
  );
}
