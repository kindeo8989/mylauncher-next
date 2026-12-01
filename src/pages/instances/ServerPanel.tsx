// RPG 서버 인스턴스 설정의 "서버" 칸: 켜면 바로 접속 · 모드팩 먼저 받아 보기. (예전에는 전체 설정 > 실행에 있었다. 저장하는 값은 그대로다)
import { useRef, useState, useSyncExternalStore } from 'react';
import { closeDialog } from '../../lib/ui';
import { getSettings, getSettingsData, saveSettings, subscribeSettings } from '../../lib/settingsStore';
import { SwitchCard } from '../settings/parts';

export default function ServerPanel() {
  const s = useSyncExternalStore(subscribeSettings, getSettings);
  const data = useSyncExternalStore(subscribeSettings, getSettingsData);

  // 모드팩 먼저 받아 보기: 켜고 끌 때 확인 창으로 한 번 물어본다.
  // 월드 백업이 꺼져 있으면 끌 때 월드가 꼬일 수 있다고 따로 알린다. 취소·Esc·바깥 누르기로 닫으면 스위치를 원래대로 돌린다.
  const dialog = useRef<HTMLDialogElement>(null);
  const [turningOn, setTurningOn] = useState<boolean | null>(null); // 확인 창이 떠 있는 동안 스위치가 가리키는 값
  const [backupOn, setBackupOn] = useState(false);
  const ask = (on: boolean) => {
    setTurningOn(on);
    setBackupOn(Boolean(s?.backupWorlds));
    dialog.current?.showModal();
  };

  return (
    <div className="settings-panel">
      <h2 className="tab-title">서버</h2>
      <SwitchCard id="set-auto-connect" title="켜면 바로 서버에 접속" desc={`게임을 켜면 ${data?.info.server ?? '서버'}에 바로 들어가요`} checked={s?.autoConnect ?? false} onChange={(v) => saveSettings({ autoConnect: v })} />
      <SwitchCard id="set-preview-channel" title="모드팩 먼저 받아 보기" desc="시험판을 먼저 받아요. 시험해 줄 친구만 켜세요. 끄면 정식판으로 돌아가요." checked={turningOn ?? s?.previewChannel ?? false} onChange={ask} />
      <dialog ref={dialog} id="preview-dialog" className="notice-dialog logout-dialog" aria-labelledby="preview-title" onClose={() => setTurningOn(null)}>
        <div className="notice-dialog-body">
          <h2 id="preview-title">{turningOn ? '시험판 모드팩을 먼저 받을까요?' : '정식 모드팩으로 돌아갈까요?'}</h2>
          <p className="versions">
            {turningOn
              ? '아직 충분히 시험하지 않은 모드가 들어 있어서 게임이 꺼지거나 월드에 문제가 생길 수 있어요. 시험해 줄 친구만 켜 주세요.'
              : '다음 게임 시작 때 정식 모드팩으로 맞춰져요. 시험판에만 있던 모드는 지워져요.'}
          </p>
          <p className="versions" hidden={Boolean(turningOn) || backupOn}>
            <b>월드 백업이 꺼져 있어요.</b>
            {' 시험판 모드로 만든 블록이 있는 월드는 열리지 않거나 망가질 수 있어요. 먼저 월드를 따로 복사해 두는 것이 좋아요.'}
          </p>
          <div className="logout-foot">
            <button className="secondary-button" type="button" onClick={() => closeDialog(dialog.current!)}>
              취소
            </button>
            <button
              type="button"
              onClick={async () => {
                const on = turningOn === true;
                await closeDialog(dialog.current!);
                saveSettings({ previewChannel: on });
              }}
            >
              {turningOn ? '켜기' : '끄기'}
            </button>
          </div>
        </div>
      </dialog>
    </div>
  );
}
