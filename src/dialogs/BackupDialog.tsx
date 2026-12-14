// 월드 백업 안내 창: 모드팩 버전이 바뀌는 첫 업데이트 전에 한 번만 알려 준다. 어느 쪽을 고르든 다시 묻지 않고 하려던 시작을 이어 간다.
// 백업은 기본이 꺼져 있어서, 켜는 걸 모르는 채 모드팩이 바뀌면 월드를 되돌릴 방법이 없다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { josa } from '../lib/josa';
import { backupRequests } from '../lib/play/playDialogs';
import { getPlayActions } from '../lib/play/playStore';
import { BACKUP_KEEP, fillSettings, getSettings, getSettingsData } from '../lib/settings/settingsStore';
import { closeDialog } from '../lib/ui';

export default function BackupDialog() {
  const request = useSyncExternalStore(backupRequests.subscribe, backupRequests.get);
  const dialog = useRef<HTMLDialogElement>(null);
  const [where, setWhere] = useState('');
  const [busy, setBusy] = useState(false);
  const data = request.data;
  const keep = getSettings()?.backupKeep ?? BACKUP_KEEP;

  useEffect(() => {
    if (!request.seq) return;
    let current = true;
    setWhere('');
    window.launcher
      .getLibraryInfo()
      .then((info) => current && setWhere(`백업 위치: ${info.root}\\instances\\${getSettingsData()?.info.instanceId ?? ''}\\mylauncher-backups`))
      .catch(() => current && setWhere('백업 위치: 게임 폴더의 mylauncher-backups'));
    dialog.current?.showModal();
    return () => {
      current = false;
    };
  }, [request.seq]);

  const finish = async (turnOn: boolean) => {
    setBusy(true);
    try {
      fillSettings(await window.launcher.setSettings(turnOn ? { backupWorlds: true, backupNoticeSeen: true } : { backupNoticeSeen: true }));
    } catch {
      getPlayActions().markBackupNoticeSeen(); // 저장하지 못해도 이번에는 다시 묻지 않고 계속한다
    }
    setBusy(false);
    await closeDialog(dialog.current!);
    if (data) getPlayActions().startGame(data.mode);
  };

  return (
    <dialog ref={dialog} id="backup-dialog" className="notice-dialog logout-dialog" aria-labelledby="backup-title">
      <div className="notice-dialog-body">
        <h2 id="backup-title">월드를 백업하고 업데이트할까요?</h2>
        <p className="versions" id="backup-desc">
          {data ? `서버 모드가 ${data.from}에서 ${josa(String(data.to), '으로/로')} 바뀌어요. 모드가 바뀐 뒤에는 월드가 깨질 수도 있어요.` : ''}
        </p>
        <p className="versions">
          {'백업은 서버 모드 버전이 바뀌는 업데이트 전에 월드(saves 폴더)를 복사해 둬요. '}
          {keep === 0 ? (
            '오래된 백업도 지우지 않고 모두 남기고, '
          ) : (
            <>
              {'최근 '}
              <b id="backup-keep">{keep}</b>
              {'개만 남기고, '}
            </>
          )}
          월드가 크면 시간과 디스크 공간을 써요. 설정에서 언제든 끄고 켤 수 있어요.
        </p>
        <p className="versions" id="backup-where">{where}</p>
        <div className="logout-foot">
          <button className="secondary-button" id="backup-skip" type="button" disabled={busy} onClick={() => finish(false)}>백업 없이 계속</button>
          <button id="backup-on" type="button" disabled={busy} onClick={() => finish(true)}>백업 켜고 계속</button>
        </div>
      </div>
    </dialog>
  );
}
