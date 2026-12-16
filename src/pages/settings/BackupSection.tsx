// 전체 설정 › 백업·되돌리기: 월드 백업(업데이트 전 복사·복원) · 되돌리기 자동 기록(타임머신).
import { useCallback, useEffect, useRef, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { Switch } from '../../components/Switch';
import { formatBytes } from '../../lib/format';
import { BACKUP_KEEP, BACKUP_KEEP_CHOICES, saveSettings, type Settings, type SettingsData } from '../../lib/settings/settingsStore';
import { inTauri, invoke } from '../../lib/tauri';
import { closeDialog } from '../../lib/ui';
import { ResetButton, Row, ScopeTag, Sec, onOff, resetKeys, sameAsDefault, type ActiveInst } from './sheet';

const BACKUP_KEYS = ['backupWorlds', 'backupKeep', 'timeMachine'];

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

export default function BackupSection({ settings: s, data, inst, folderMissing, backupRoot, visible }: { settings: Settings | null; data: SettingsData | null; inst: ActiveInst | null; folderMissing: boolean; backupRoot: string; visible: boolean }) {
  // ---- 월드 백업 · 복원 창 ----
  const backupKeep = s?.backupKeep ?? BACKUP_KEEP;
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
  // 화면은 이름 두 개만 보내고, 경로 검사와 안전 백업은 메인이 한다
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

  // ---- 되돌리기(타임머신) 기록 (Rust game/safety/timemachine.rs tm_usage·tm_clear_all). 묶음이 화면에 보일 때 용량을 계산한다 ----
  const [tm, setTm] = useState<{ ok: boolean; bytes: number; records: number } | null>(null);
  const [tmNote, setTmNote] = useState('');
  const [tmBusy, setTmBusy] = useState(false);
  const refreshTm = useCallback(async () => {
    if (!inTauri) return;
    setTm(await invoke<{ ok: boolean; bytes: number; records: number }>('tm_usage').catch(() => null));
  }, []);
  const clearTm = async () => {
    setTmBusy(true);
    try {
      const r = await invoke<{ ok: boolean; error?: string; cleaned?: number }>('tm_clear_all');
      setTmNote(r.ok ? '되돌리기 기록을 모두 휴지통으로 보냈어요' : (r.error ?? '지우지 못했어요'));
      await refreshTm();
    } catch {
      setTmNote('지우지 못했어요');
    } finally {
      setTmBusy(false);
    }
  };
  useEffect(() => {
    if (visible && !folderMissing) refreshTm();
  }, [visible, folderMissing, refreshTm]);

  return (
    <Sec
      id="s-backup"
      title="백업·되돌리기"
      desc="월드를 복사해 두거나, 바꾸기 전 상태로 되돌릴 때 써요"
      reset={<ResetButton name="백업·되돌리기" isDefault={() => sameAsDefault(BACKUP_KEYS)} onReset={() => resetKeys('백업·되돌리기', BACKUP_KEYS)} />}
    >
      <h3 id="g-backup">월드 백업</h3>
      <div className="sp-card">
        <Row def={['backupWorlds']} k="세이브 저장 백업" title="업데이트 전에 월드 백업" desc="서버 모드가 바뀌기 전에 월드를 복사해 둬요">
          <Switch id="set-backup-worlds" label="업데이트 전에 월드 백업" checked={s?.backupWorlds ?? false} onChange={(v) => saveSettings({ backupWorlds: v }, { label: `업데이트 전에 월드 백업: ${onOff(v)}` })} />
        </Row>
        <Row def={['backupKeep']} k="세이브 백업 개수" title="백업 보관 개수" desc={backupKeep === 0 ? '오래된 백업도 지우지 않고 모두 남겨요' : '넘는 만큼 오래된 백업부터 지워요'}>
          <Dropdown
            value={String(backupKeep)}
            onChange={(v) => saveSettings({ backupKeep: Number(v) }, { label: `백업 보관 개수: ${Number(v) === 0 ? '모두 남기기' : `최근 ${v}개`}` })}
            ariaLabel="백업 보관 개수"
            field={false}
            fit
            options={BACKUP_KEEP_CHOICES.map((n) => ({ value: String(n), label: n === 0 ? '모두 남기기' : `최근 ${n}개` }))}
          />
        </Row>
        <Row
          k="세이브 복구 되돌리기 백업"
          title="백업에서 복원"
          tags={<ScopeTag inst={inst} />}
          desc={inst ? '월드 하나를 백업 때로 되돌려요. 지금 월드는 지우지 않고 옮겨 둬요' : '인스턴스를 고르면 쓸 수 있어요'}
          after={
            <>
              {backupRoot && (
                <span className="sp-path" title={backupRoot}>
                  {backupRoot}
                </span>
              )}
              {restoreMessage && <span className="sp-m sp-done">{restoreMessage}</span>}
            </>
          }
        >
          <span className="sp-acts">
            <button type="button" className="sp-b" disabled={!inst || folderMissing} title={folderMissing ? '게임 폴더를 찾을 수 없어요' : undefined} onClick={() => window.launcher.openBackupsFolder()}>
              폴더 열기
            </button>
            <button type="button" className="sp-b" disabled={!inst || folderMissing} title={folderMissing ? '게임 폴더를 찾을 수 없어요' : undefined} onClick={openRestore}>
              복원
            </button>
          </span>
        </Row>
      </div>

      <h3 id="b-tm">되돌리기</h3>
      <div className="sp-card">
        <Row def={['timeMachine']} k="되돌리기 타임머신 기록 스냅샷 백업 모드" title="되돌리기 자동 기록" desc="모드·팩·버전을 바꾸기 전 상태를 기록해요. 인스턴스 ⋯ 메뉴 › 되돌리기에서 되돌려요 (월드는 담지 않아요)">
          <Switch id="set-time-machine" label="되돌리기 자동 기록" checked={data?.settings.timeMachine ?? true} onChange={(v) => saveSettings({ timeMachine: v }, { label: `되돌리기 자동 기록: ${onOff(v)}` })} />
        </Row>
        <Row
          k="되돌리기 타임머신 기록 지우기 용량 스냅샷"
          title="되돌리기 기록이 쓰는 공간"
          desc={tmNote || (!tm ? '계산하는 중…' : `기록 ${tm.records}개 · ${formatBytes(tm.bytes)} (인스턴스와 같은 파일은 공간을 쓰지 않아요) · 인스턴스마다 최근 20개 + 2주 동안 하루 하나만 남겨요`)}
        >
          <button type="button" className="sp-b" disabled={folderMissing || tmBusy || !tm?.records} title={folderMissing ? '게임 폴더를 찾을 수 없어요' : undefined} onClick={clearTm}>
            {tmBusy ? '지우는 중…' : '모두 지우기'}
          </button>
        </Row>
      </div>

      {/* 백업에서 월드 복원 창 */}
      <dialog ref={restoreDialog} id="restore-dialog" className="notice-dialog logout-dialog" aria-labelledby="restore-title">
        <div className="notice-dialog-body">
          <h2 id="restore-title">백업에서 월드 복원</h2>
          <p className="versions" hidden={backups.length > 0}>
            복원할 백업이 아직 없어요. 월드 백업을 켜 두면, 서버 모드 업데이트 전에 자동으로 만들어져요.
          </p>
          <div hidden={backups.length === 0}>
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
          <p className="versions" hidden={!restoreError}>
            {restoreError}
          </p>
          <div className="logout-foot">
            <button className="secondary-button" type="button" disabled={restoreBusy} onClick={() => closeDialog(restoreDialog.current!)}>
              닫기
            </button>
            <button type="button" hidden={backups.length === 0} disabled={restoreBusy} onClick={restore}>
              {restoreBusy ? '복원 중…' : '복원'}
            </button>
          </div>
        </div>
      </dialog>
    </Sec>
  );
}
