// RPG 서버 인스턴스 설정의 "서버" 묶음: 켜면 바로 접속 · 서버 모드 · 시험판 받기. (예전에는 전체 설정 > 실행에 있었다. 저장하는 값은 그대로다)
import { useRef, useState, useSyncExternalStore } from 'react';
import { formatSize } from '../../lib/format';
import { closeDialog } from '../../lib/ui';
import { getSettings, getSettingsData, saveSettings, subscribeSettings } from '../../lib/settings/settingsStore';
import { Switch } from '../settings/parts';
import { Row, Sec } from './settingsParts';
import type { UpdateInfo } from './types';

export default function ServerPanel({ update, onServerMods }: { update?: UpdateInfo; onServerMods: () => void }) {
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
    <Sec id="is-server" icon={''} title="서버">
      <Row title="켜면 바로 서버에 접속" desc={`게임을 켜면 ${data?.info.server ?? '서버'}에 바로 들어가요`}>
        <Switch id="set-auto-connect" label="켜면 바로 서버에 접속" checked={s?.autoConnect ?? false} onChange={(v) => saveSettings({ autoConnect: v })} />
      </Row>
      <Row title="서버가 켜져 있을 때만 접속" desc="서버가 꺼져 있으면 접속하지 않고 메인 화면으로 시작해요">
        <Switch id="set-auto-connect-online" label="서버가 켜져 있을 때만 접속" checked={s?.autoConnectOnlyOnline ?? true} onChange={(v) => saveSettings({ autoConnectOnlyOnline: v })} />
      </Row>
      <Row title="서버 모드" desc={update?.hasUpdate ? `새로 받을 모드 ${update.serverCount ?? 0}개${update.serverBytes ? ` · ${formatSize(update.serverBytes)}` : ''} · 플레이하면 알아서 받아요` : '플레이할 때마다 서버와 맞춰요'}>
        <button type="button" className="outline-button" onClick={onServerMods}>
          보기
        </button>
      </Row>
      <Row title="서버 모드 시험판 받기" desc="서버 모드의 시험판을 먼저 받아요. 시험해 줄 친구만 켜세요. 끄면 정식판으로 돌아가요.">
        <Switch id="set-preview-channel" label="서버 모드 시험판 받기" checked={turningOn ?? s?.previewChannel ?? false} onChange={ask} />
      </Row>
      <dialog ref={dialog} id="preview-dialog" className="notice-dialog logout-dialog" aria-labelledby="preview-title" onClose={() => setTurningOn(null)}>
        <div className="notice-dialog-body">
          <h2 id="preview-title">{turningOn ? '서버 모드 시험판을 먼저 받을까요?' : '서버 모드 정식판으로 돌아갈까요?'}</h2>
          <p className="versions">
            {turningOn
              ? '아직 충분히 시험하지 않은 모드가 들어 있어서 게임이 꺼지거나 월드에 문제가 생길 수 있어요. 시험해 줄 친구만 켜 주세요.'
              : '다음 게임 시작 때 서버 모드 정식판으로 맞춰져요. 시험판에만 있던 모드는 지워져요.'}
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
    </Sec>
  );
}
