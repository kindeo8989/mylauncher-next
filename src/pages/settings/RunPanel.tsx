import { useCallback, useEffect, useRef, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { closeDialog } from '../../lib/ui';
import { BACKUP_KEEP, saveSettings, type Settings, type SettingsData } from '../../lib/settingsStore';
import { InstanceSlot, Switch, SwitchCard } from './parts';

// 게임 폴더 위치(저장 위치 탭과 같이 쓴다). 위치를 바꾸면 'mylauncher:library-changed'로 알린다.
export function useLibraryInfo(trigger: number) {
  const [info, setInfo] = useState<{ root: string; missing: boolean } | null>(null);
  const load = useCallback(async () => {
    try {
      setInfo(await window.launcher.getLibraryInfo());
    } catch {
      setInfo(null);
    }
  }, []);
  useEffect(() => {
    load();
  }, [trigger, load]);
  useEffect(() => {
    window.addEventListener('mylauncher:library-changed', load);
    return () => window.removeEventListener('mylauncher:library-changed', load);
  }, [load]);
  return info;
}

interface Backup {
  name: string;
  kind: string;
  at: number;
  from?: string;
  to?: string;
  worlds: string[];
}
const restoreDate = (ms: number) => new Date(ms).toLocaleString('ko-KR', { dateStyle: 'medium', timeStyle: 'short' });
const restoreLabel = (b: Backup) => (b.kind === 'restore' ? `${restoreDate(b.at)} · 복원 전에 옮겨 둔 월드` : `${restoreDate(b.at)} · 서버 모드 ${b.from} → ${b.to} 업데이트 전`);

export default function RunPanel({ settings, data, loadSeq, hidden }: { settings: Settings | null; data: SettingsData | null; loadSeq: number; hidden: boolean }) {
  const library = useLibraryInfo(loadSeq);
  const s = settings;
  // 저장된 값으로 칸을 채운다 (범위를 벗어난 값은 가장 가까운 값으로 바뀌어 다시 채워진다)
  const [parallel, setParallel] = useState('');
  useEffect(() => {
    if (s) setParallel(String(s.downloadParallel));
  }, [s]);

  // ---- 백업에서 월드 복원 ----
  // 백업(날짜·버전)을 고르면 그 안의 월드 목록이 바뀌고, 월드를 골라 [복원]을 누르면 메인이 복원한다.
  // 화면은 이름 두 개만 보내고, 경로 검사와 안전 백업은 메인이 한다.
  const restoreDialog = useRef<HTMLDialogElement>(null);
  const [backups, setBackups] = useState<Backup[]>([]);
  const [backupIndex, setBackupIndex] = useState('0');
  const [world, setWorld] = useState('');
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [restoreError, setRestoreError] = useState('');
  const [restoreMessage, setRestoreMessage] = useState('');
  const worlds = backups[Number(backupIndex)]?.worlds ?? [];

  const openRestore = async () => {
    setRestoreMessage('');
    setRestoreError('');
    const list: Backup[] = await window.launcher.listBackups();
    setBackups(list);
    setBackupIndex('0');
    setWorld(list[0]?.worlds[0] ?? '');
    setRestoreBusy(false);
    restoreDialog.current?.showModal();
  };
  const restore = async () => {
    const backup = backups[Number(backupIndex)];
    if (!backup || !world) return;
    setRestoreBusy(true);
    setRestoreError('');
    const dialog = restoreDialog.current!;
    dialog.dataset.busy = 'true'; // 복원이 끝날 때까지 창이 닫히지 않게 한다
    let result: { ok: boolean; error?: string; safety?: string };
    try {
      result = await window.launcher.restoreWorld(backup.name, world);
    } catch (error) {
      result = { ok: false, error: String((error as Error).message || error) };
    } finally {
      delete dialog.dataset.busy;
      setRestoreBusy(false);
    }
    if (result.ok) {
      await closeDialog(dialog);
      setRestoreMessage(result.safety ? `"${world}" 월드를 복원했어요. 이전 월드는 백업 폴더의 ${result.safety}에 옮겨 뒀어요.` : `"${world}" 월드를 복원했어요.`);
    } else setRestoreError(`${result.error} (지금 월드는 그대로예요.)`);
  };

  // 백업은 인스턴스 폴더마다 따로 있다. 아래 복원·폴더 열기는 지금 고른 인스턴스의 것
  const backupPath = library && data?.info.instanceId ? `${library.root}\\instances\\${data.info.instanceId}\\mylauncher-backups` : '';

  return (
    <div className="settings-panel" data-tab-panel="run" hidden={hidden}>
      <h2 className="tab-title">실행</h2>
      <p className="versions">게임을 켤 때 런처가 할 일을 정해요</p>
      <InstanceSlot />
      <SwitchCard id="set-close-on-launch" title="게임을 실행하면 런처 닫기" desc="런처가 닫혀도 게임은 계속 켜져 있어요." checked={s?.closeOnLaunch ?? false} onChange={(v) => saveSettings({ closeOnLaunch: v })} />
      <SwitchCard id="set-close-to-tray" title="창을 닫아도 트레이에서 계속 실행" desc="X를 눌러도 꺼지지 않고 트레이에 남아요. 완전히 끄려면 트레이 아이콘을 오른쪽 클릭해요." checked={s?.closeToTray ?? false} onChange={(v) => saveSettings({ closeToTray: v })} />
      <SwitchCard id="set-hide-to-tray" title="게임 중에는 런처를 트레이로 숨기기" desc="게임하는 동안 숨었다가 게임이 끝나면 다시 나타나요. 켜면 '런처 닫기'는 꺼져요." checked={s?.hideToTray ?? false} onChange={(v) => saveSettings({ hideToTray: v })} />
      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>동시에 받는 파일 수</h2>
            <p className="versions">게임·모드·모드팩 파일을 한 번에 몇 개씩 받을지 정해요. 높이면 빨라질 수 있지만, 받는 서버가 연결을 끊거나 인터넷이 불안정하면 낮춰 보세요. (1~64, 기본 20)</p>
          </div>
          <input
            className="text-input narrow"
            id="set-download-parallel"
            type="number"
            min="1"
            max="64"
            inputMode="numeric"
            aria-label="동시에 받는 파일 수"
            value={parallel}
            onChange={(e) => setParallel(e.target.value)}
            onBlur={(e) => {
              if (s && e.target.value !== String(s.downloadParallel)) saveSettings({ downloadParallel: e.target.value });
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.currentTarget.blur();
            }}
          />
        </div>
      </div>
      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>서버 모드 업데이트 전에 월드 백업</h2>
            <p className="versions">{`서버 모드가 바뀌기 전에 월드를 복사해 둬요. 최근 ${BACKUP_KEEP}개만 남기고, 아래 [백업에서 복원]으로 되돌려요.`}</p>
            <p className="versions" id="backup-location" title={backupPath}>{backupPath ? `고른 인스턴스(${data?.info.instance})의 백업 위치: ${backupPath}` : ''}</p>
          </div>
          <Switch id="set-backup-worlds" label="서버 모드 업데이트 전에 월드 백업" checked={s?.backupWorlds ?? false} onChange={(v) => saveSettings({ backupWorlds: v })} />
        </div>
        <div className="row row-actions">
          <button className="secondary-button" id="restore-backup" type="button" onClick={openRestore}>백업에서 복원</button>
          <button className="secondary-button" id="open-backups-folder" type="button" onClick={() => window.launcher.openBackupsFolder()}>백업 폴더 열기</button>
        </div>
        <div className="row">
          <p className="versions" id="restore-message" hidden={!restoreMessage}>{restoreMessage}</p>
        </div>
      </div>

      {/* 백업에서 월드 복원 창 */}
      <dialog ref={restoreDialog} id="restore-dialog" className="notice-dialog logout-dialog" aria-labelledby="restore-title">
        <div className="notice-dialog-body">
          <h2 id="restore-title">백업에서 월드 복원</h2>
          <p className="versions" id="restore-empty" hidden={backups.length > 0}>복원할 백업이 아직 없어요. 설정에서 월드 백업을 켜 두면, 서버 모드 업데이트 전에 자동으로 만들어져요.</p>
          <div id="restore-fields" hidden={backups.length === 0}>
            <div className="restore-field">
              <span>백업</span>
              <Dropdown
                value={backupIndex}
                options={backups.map((b, i) => ({ value: String(i), label: restoreLabel(b) }))}
                ariaLabel="백업"
                field={false}
                fit
                liveKeys
                onChange={(v) => {
                  setBackupIndex(v);
                  setWorld(backups[Number(v)]?.worlds[0] ?? '');
                }}
              />
            </div>
            <div className="restore-field">
              <span>월드</span>
              <Dropdown value={world} options={worlds.map((w) => ({ value: w, label: w }))} ariaLabel="월드" field={false} fit liveKeys onChange={setWorld} />
            </div>
            <p className="versions">고른 월드 하나만 백업 내용으로 바뀌어요. 지금 월드는 지워지지 않고 백업 폴더의 restore-before 폴더로 옮겨 두니, 마음이 바뀌면 다시 복원할 수 있어요. 게임이 꺼져 있을 때만 할 수 있어요.</p>
          </div>
          <p className="versions" id="restore-error" hidden={!restoreError}>{restoreError}</p>
          <div className="logout-foot">
            <button className="secondary-button" id="restore-cancel" type="button" disabled={restoreBusy} onClick={() => closeDialog(restoreDialog.current!)}>닫기</button>
            <button id="restore-ok" type="button" hidden={backups.length === 0} disabled={restoreBusy} onClick={restore}>{restoreBusy ? '복원 중...' : '복원'}</button>
          </div>
        </div>
      </dialog>
    </div>
  );
}
