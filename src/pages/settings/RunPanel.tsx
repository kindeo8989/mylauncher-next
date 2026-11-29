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
const restoreLabel = (b: Backup) => (b.kind === 'restore' ? `${restoreDate(b.at)} · 복원 전에 옮겨 둔 월드` : `${restoreDate(b.at)} · 모드팩 ${b.from} → ${b.to} 업데이트 전`);

export default function RunPanel({ settings, data, loadSeq, hidden }: { settings: Settings | null; data: SettingsData | null; loadSeq: number; hidden: boolean }) {
  const library = useLibraryInfo(loadSeq);
  const managed = data?.info.managed !== false;
  const s = settings;

  // ---- 모드팩 먼저 받아 보기: 켜고 끌 때 앱 안의 확인 창으로 한 번 물어본다 ----
  // 월드 백업이 꺼져 있으면 끌 때 월드가 꼬일 수 있다고 따로 알린다. 취소·Esc·바깥 누르기로 닫으면 스위치를 원래대로 돌린다.
  const previewDialog = useRef<HTMLDialogElement>(null);
  const previewConfirmed = useRef(false);
  const [previewTurningOn, setPreviewTurningOn] = useState<boolean | null>(null); // 확인 창이 떠 있는 동안 스위치가 가리키는 값
  const [previewBackupOn, setPreviewBackupOn] = useState(false);
  const askPreview = (turningOn: boolean) => {
    previewConfirmed.current = false;
    setPreviewTurningOn(turningOn);
    setPreviewBackupOn(Boolean(s?.backupWorlds));
    previewDialog.current?.showModal();
  };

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

  const backupPath = library ? `${library.root}\\game\\mylauncher-backups` : '';

  return (
    <div className="settings-panel" data-tab-panel="run" hidden={hidden}>
      <h2 className="tab-title">실행</h2>
      <p className="versions">게임을 켤 때 런처가 할 일을 정해요</p>
      <InstanceSlot />
      <SwitchCard
        id="set-auto-connect"
        title="켜면 바로 서버에 접속"
        scope="RPG 서버 전용"
        desc={managed ? `${data?.info.server ?? ''}에 바로 들어가요` : '다른 인스턴스는 그 인스턴스 설정의 "켜면 바로 서버에 접속"에서 정해요.'}
        checked={s?.autoConnect ?? false}
        onChange={(v) => saveSettings({ autoConnect: v })}
      />
      <SwitchCard id="set-close-on-launch" title="게임을 실행하면 런처 닫기" desc="런처가 닫혀도 게임은 계속 켜져 있어요." checked={s?.closeOnLaunch ?? false} onChange={(v) => saveSettings({ closeOnLaunch: v })} />
      <SwitchCard id="set-close-to-tray" title="창을 닫아도 트레이에서 계속 실행" desc="X를 눌러도 꺼지지 않고 트레이에 남아요. 완전히 끄려면 트레이 아이콘을 오른쪽 클릭해요." checked={s?.closeToTray ?? false} onChange={(v) => saveSettings({ closeToTray: v })} />
      <SwitchCard id="set-hide-to-tray" title="게임 중에는 런처를 트레이로 숨기기" desc="게임하는 동안 숨었다가 게임이 끝나면 다시 나타나요. 켜면 '런처 닫기'는 꺼져요." checked={s?.hideToTray ?? false} onChange={(v) => saveSettings({ hideToTray: v })} />
      <SwitchCard id="set-play-after-update" title="모드를 받은 뒤 바로 게임 시작" scope="RPG 서버 전용" desc="홈에서 모드를 다 받으면 게임까지 바로 켜요" checked={s?.playAfterUpdate ?? false} onChange={(v) => saveSettings({ playAfterUpdate: v })} />
      <SwitchCard id="set-preview-channel" title="모드팩 먼저 받아 보기" scope="RPG 서버 전용" desc="시험판을 먼저 받아요. 시험해 줄 친구만 켜세요. 끄면 정식판으로 돌아가요." checked={previewTurningOn ?? s?.previewChannel ?? false} onChange={askPreview} />
      <div className="card">
        <div className="row">
          <div className="row-text">
            <h2>모드팩 업데이트 전에 월드 백업</h2>
            <p className="versions">{`모드팩이 바뀌기 전에 월드를 복사해 둬요. 최근 ${BACKUP_KEEP}개만 남기고, 아래 [백업에서 복원]으로 되돌려요.`}</p>
            <p className="versions" id="backup-location" title={backupPath}>{backupPath ? `백업 위치: ${backupPath}` : ''}</p>
          </div>
          <Switch id="set-backup-worlds" label="모드팩 업데이트 전에 월드 백업" checked={s?.backupWorlds ?? false} onChange={(v) => saveSettings({ backupWorlds: v })} />
        </div>
        <div className="row row-actions">
          <button className="secondary-button" id="restore-backup" type="button" onClick={openRestore}>백업에서 복원</button>
          <button className="secondary-button" id="open-backups-folder" type="button" onClick={() => window.launcher.openBackupsFolder()}>백업 폴더 열기</button>
        </div>
        <div className="row">
          <p className="versions" id="restore-message" hidden={!restoreMessage}>{restoreMessage}</p>
        </div>
      </div>

      {/* 시험판 모드팩 확인 창 */}
      <dialog
        ref={previewDialog}
        id="preview-dialog"
        className="notice-dialog logout-dialog"
        aria-labelledby="preview-title"
        onClose={() => setPreviewTurningOn(null)} // 취소하면 스위치를 원래대로 (확인했다면 저장한 값이 보인다)
      >
        <div className="notice-dialog-body">
          <h2 id="preview-title">{previewTurningOn ? '시험판 모드팩을 먼저 받을까요?' : '정식 모드팩으로 돌아갈까요?'}</h2>
          <p className="versions" id="preview-desc">
            {previewTurningOn
              ? '아직 충분히 시험하지 않은 모드가 들어 있어서 게임이 꺼지거나 월드에 문제가 생길 수 있어요. 시험해 줄 친구만 켜 주세요.'
              : '다음 게임 시작 때 정식 모드팩으로 맞춰져요. 시험판에만 있던 모드는 지워져요.'}
          </p>
          <p className="versions" id="preview-warn" hidden={Boolean(previewTurningOn) || previewBackupOn}>
            <b>월드 백업이 꺼져 있어요.</b>
            {" 시험판 모드로 만든 블록이 있는 월드는 열리지 않거나 망가질 수 있어요. 먼저 월드를 따로 복사해 두는 것이 좋아요."}
          </p>
          <div className="logout-foot">
            <button className="secondary-button" id="preview-cancel" type="button" onClick={() => closeDialog(previewDialog.current!)}>취소</button>
            <button
              id="preview-ok"
              type="button"
              onClick={async () => {
                previewConfirmed.current = true;
                const turningOn = previewTurningOn === true;
                await closeDialog(previewDialog.current!);
                saveSettings({ previewChannel: turningOn });
              }}
            >
              {previewTurningOn ? '켜기' : '끄기'}
            </button>
          </div>
        </div>
      </dialog>

      {/* 백업에서 월드 복원 창 */}
      <dialog ref={restoreDialog} id="restore-dialog" className="notice-dialog logout-dialog" aria-labelledby="restore-title">
        <div className="notice-dialog-body">
          <h2 id="restore-title">백업에서 월드 복원</h2>
          <p className="versions" id="restore-empty" hidden={backups.length > 0}>복원할 백업이 아직 없어요. 설정에서 월드 백업을 켜 두면, 모드팩 업데이트 전에 자동으로 만들어져요.</p>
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
