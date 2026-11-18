// 관리 화면의 "세계" 탭: 이 인스턴스의 saves 폴더에 있는 세계를 보고, 백업하고(복사), 지운다(휴지통).
// 세계를 바꾸는 일은 게임이 꺼져 있을 때만 된다 (Rust가 막고 안내한다).
import { useCallback, useEffect, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { formatSize } from '../../lib/format';
import { GLYPH, Icon, NameEl } from '../mods/helpers';
import type { Ask } from './parts';
import type { InstWorld, InstWorldsResult, Instance } from './types';

export function WorldsTab({ inst, busy, askUser }: { inst: Instance; busy: boolean; askUser: (a: Omit<Ask, 'resolve'>) => Promise<string | null> }) {
  const [worlds, setWorlds] = useState<InstWorld[] | null>(null);
  const [note, setNote] = useState('');
  const [working, setWorking] = useState(false);
  const id = inst.id;

  const apply = useCallback((r: InstWorldsResult, okNote?: string) => {
    if (!r.ok) return setNote(r.error ?? '바꾸지 못했어요.');
    setWorlds(r.worlds ?? []);
    setNote(okNote ?? '');
  }, []);

  const run = async (cmd: string, args: Record<string, unknown>, okNote: (r: InstWorldsResult) => string) => {
    setWorking(true);
    setNote(cmd === 'inst_world_backup' ? '백업하는 중... 큰 세계는 시간이 걸려요.' : '');
    try {
      const r = await invoke<InstWorldsResult>(cmd, { id, ...args });
      apply(r, r.ok ? okNote(r) : undefined);
    } catch (e) {
      setNote(String(e));
    } finally {
      setWorking(false);
    }
  };

  useEffect(() => {
    let stale = false;
    invoke<InstWorldsResult>('inst_worlds_list', { id })
      .then((r) => !stale && apply(r))
      .catch((e) => !stale && setNote(String(e)));
    return () => {
      stale = true;
    };
  }, [id, apply]);

  const remove = async (w: InstWorld) => {
    const ok = await askUser({ title: `'${w.name}' 세계를 지울까요?`, text: '휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요. 지우기 전에 백업해 두면 더 안전해요.', okLabel: '휴지통으로 보내기', danger: true });
    if (ok !== null) run('inst_world_delete', { name: w.name }, () => `'${w.name}'을(를) 휴지통으로 보냈어요.`);
  };

  const locked = working || busy;
  return (
    <div className="inst-panel inst-mods">
      <div className="inst-pack-tools">
        <button className="outline-button" type="button" onClick={() => invoke('inst_worlds_open_folder', { id })}>
          세계 폴더 열기
        </button>
        <button className="outline-button" type="button" onClick={() => invoke('inst_backups_open_folder', { id })}>
          백업 폴더 열기
        </button>
      </div>
      <p className="versions inst-note" role="status">
        {note || (worlds ? `${worlds.length}개` : '세계 목록을 읽는 중...')}
      </p>
      {worlds && worlds.length === 0 && <p className="versions">아직 세계가 없어요. 이 인스턴스로 게임을 켜서 세계를 만들면 여기에 나와요.</p>}
      {worlds && worlds.length > 0 && (
        <div className="mod-card">
          <ul className="mod-list">
            {worlds.map((w) => (
              <li key={w.name} className="mod-row" title={w.name}>
                <div className={`mod-icon${w.icon ? ' has-img' : ''}`}>{w.icon ? <img src={w.icon} alt="" /> : <Icon glyph={GLYPH.box} />}</div>
                <div className="mod-main">
                  <NameEl text={w.name} />
                  <div className="mod-desc">{w.playedMs ? `마지막 플레이 ${new Date(w.playedMs).toLocaleString('ko-KR')}` : '플레이 기록 없음'}</div>
                </div>
                <div className="mod-status">
                  <span className="mod-size">{formatSize(w.size)}</span>
                </div>
                <button className="outline-button" type="button" disabled={locked} title="이 세계를 백업 폴더로 복사해요" onClick={() => run('inst_world_backup', { name: w.name }, () => `'${w.name}'을(를) 백업했어요.`)}>
                  백업
                </button>
                <button className="icon-button" type="button" title="휴지통으로 보내기" aria-label={`${w.name} 지우기`} disabled={locked} onClick={() => remove(w)}>
                  <Icon glyph={GLYPH.trash} />
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
