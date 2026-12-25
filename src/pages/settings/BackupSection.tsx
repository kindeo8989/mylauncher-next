// 전체 설정 › 백업·되돌리기: 월드 백업(업데이트 전 복사·복원) · 되돌리기 자동 기록(타임머신).
import { useCallback, useEffect, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { Switch } from '../../components/Switch';
import { formatBytes } from '../../lib/format';
import { BACKUP_KEEP, BACKUP_KEEP_CHOICES, saveSettings, type Settings, type SettingsData } from '../../lib/settings/settingsStore';
import { inTauri, invoke } from '../../lib/tauri';
import RestoreWorldDialog from '../../dialogs/RestoreWorldDialog';
import { ResetButton, Row, ScopeTag, Sec, onOff, resetKeys, sameAsDefault, type ActiveInst } from './sheet';

const BACKUP_KEYS = ['backupWorlds', 'backupKeep', 'timeMachine'];

export default function BackupSection({ settings: s, data, inst, folderMissing, backupRoot, visible }: { settings: Settings | null; data: SettingsData | null; inst: ActiveInst | null; folderMissing: boolean; backupRoot: string; visible: boolean }) {
  // ---- 월드 백업 · 복원 창 ----
  const backupKeep = s?.backupKeep ?? BACKUP_KEEP;
  const [restoreOpen, setRestoreOpen] = useState(false);
  const [restoreMessage, setRestoreMessage] = useState('');
  const openRestore = () => {
    setRestoreMessage('');
    setRestoreOpen(true);
  };

  // 지금 저장된 값(settings)을 먼저 본다: data.settings는 화면을 열 때 받은 값이라 저장해도 바뀌지 않는다
  const timeMachine = (s ?? data?.settings)?.timeMachine ?? true;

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
        <Row def={['backupWorlds']} k="세이브 저장 백업" title="업데이트 전에 월드 백업" desc="모드팩을 업데이트하거나 다시 설치하기 전에 월드를 복사해 둬요 (서버 모드가 바뀔 때도)">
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
        <Row def={['timeMachine']} k="되돌리기 타임머신 기록 스냅샷 백업 모드" title="되돌리기 자동 기록" desc="모드·팩·버전을 바꾸기 전 상태를 기록해요. 인스턴스 ⋯ 메뉴 › 예전 상태로에서 되돌려요 (월드는 담지 않아요)">
          <Switch id="set-time-machine" label="되돌리기 자동 기록" checked={timeMachine} onChange={(v) => saveSettings({ timeMachine: v }, { label: `되돌리기 자동 기록: ${onOff(v)}` })} />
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

      <RestoreWorldDialog open={restoreOpen} onClose={() => setRestoreOpen(false)} onRestored={setRestoreMessage} />
    </Sec>
  );
}
