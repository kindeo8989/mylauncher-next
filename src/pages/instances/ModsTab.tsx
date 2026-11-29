// 관리 화면의 "모드" 탭: 이 인스턴스의 mods 폴더를 보고, 켜고 끄고, 지우고(휴지통), 파일을 추가한다 (고른 인스턴스와 상관없이 id로 동작).
// 서버 모드로 관리하는 인스턴스(기본 인스턴스)는 서버 목록이 정하므로 안내만 보여 준다.
import { useCallback, useEffect, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { useApp } from '../../app/AppContext';
import { instanceChanged } from '../../lib/playFlow';
import { formatSize } from '../../lib/format';
import { GLYPH, Icon, ModIconBox, NameEl, RowSwitch } from '../mods/helpers';
import type { InstMod, InstModsResult, Instance, ModUpdate } from './types';
import { useFileDrop } from './useFileDrop';
import { FindDialog } from './FindDialog';
import { CardMenu } from './parts';
import { ServerModList } from '../mods/ServerModList';

const displayName = (m: InstMod) => m.name || m.file.replace(/\.disabled$/i, '').replace(/\.jar$/i, '');

export function ModsTab({ inst, busy }: { inst: Instance; busy: boolean }) {
  const [mods, setMods] = useState<InstMod[] | null>(null);
  const [managed, setManaged] = useState(false);
  const [query, setQuery] = useState('');
  const [note, setNote] = useState('');
  const [working, setWorking] = useState(false); // 바꾸는 동안 또 누르지 않게
  const [finding, setFinding] = useState(false); // 모드 받기 창
  const { showPage } = useApp();
  const id = inst.id;
  const [selected, setSelected] = useState(false); // 이 인스턴스를 지금 골라 두었는지 (서버 인스턴스 안내에 쓴다)
  useEffect(() => {
    invoke<{ ok: boolean; active?: string }>('instances_list')
      .then((r) => setSelected(r.ok && r.active === id))
      .catch(() => {});
  }, [id]);

  // 결과를 화면에 반영한다. 실패하면 이유만 보여 주고 목록은 그대로 둔다.
  const apply = useCallback((r: InstModsResult, okNote?: string) => {
    if (r.canceled) return;
    if (!r.ok) return setNote(r.error ?? '바꾸지 못했어요.');
    setManaged(Boolean(r.managed));
    setMods(r.mods ?? []);
    const parts: string[] = [];
    if (r.added?.length) parts.push(`${r.added.length}개를 넣었어요.`);
    if (r.skipped?.length) parts.push(`건너뜀: ${r.skipped.join(' / ')}`);
    setNote(parts.join(' ') || okNote || '');
  }, []);

  const run = useCallback(
    // 성공하면 true
    async (cmd: string, args: Record<string, unknown>, okNote?: string): Promise<boolean> => {
      setWorking(true);
      try {
        const r = await invoke<InstModsResult>(cmd, { id, ...args });
        apply(r, okNote);
        return r.ok;
      } catch (e) {
        setNote(String(e));
        return false;
      } finally {
        setWorking(false);
      }
    },
    [id, apply],
  );

  // ---- 업데이트 ----
  const [updates, setUpdates] = useState<Record<string, ModUpdate>>({}); // 파일 이름 → 새 버전
  const [checking, setChecking] = useState(false);
  const checkUpdates = async () => {
    setChecking(true);
    setNote('업데이트를 확인하는 중...');
    try {
      const r = await invoke<{ ok: boolean; error?: string; updates?: ModUpdate[] }>('inst_mods_check_updates', { id });
      if (!r.ok) return setNote(r.error ?? '확인하지 못했어요.');
      const list = r.updates ?? [];
      setUpdates(Object.fromEntries(list.map((u) => [u.file, u])));
      setNote(list.length ? `${list.length}개 모드에 새 버전이 있어요.` : '모두 최신이에요. (Modrinth에 없는 모드는 확인하지 못해요)');
    } catch (e) {
      setNote(String(e));
    } finally {
      setChecking(false);
    }
  };
  const dropUpdate = (file: string) =>
    setUpdates((u) => {
      const { [file]: _gone, ...rest } = u;
      return rest;
    });
  const updateOne = async (file: string) => {
    const u = updates[file];
    if (u && (await run('inst_mod_update', { fileName: file, versionId: u.versionId }, '새 버전으로 바꿨어요. 옛 파일은 휴지통에 있어요.'))) dropUpdate(file);
  };
  const updateAll = async () => {
    let done = 0;
    for (const u of Object.values(updates)) {
      if (!(await run('inst_mod_update', { fileName: u.file, versionId: u.versionId }))) return; // 실패하면 이유를 보여 주고 멈춘다
      dropUpdate(u.file);
      done++;
    }
    setNote(`${done}개를 새 버전으로 바꿨어요. 옛 파일은 휴지통에 있어요.`);
  };
  const updateCount = Object.keys(updates).length;

  useEffect(() => {
    let stale = false;
    invoke<InstModsResult>('inst_mods_list', { id })
      .then((r) => !stale && apply(r))
      .catch((e) => !stale && setNote(String(e)));
    return () => {
      stale = true;
    };
  }, [id, apply]);

  // 파일을 창 위로 끌어다 놓으면 추가한다 (탭이 열려 있는 동안만)
  const onDrop = useCallback((files: string[]) => run('inst_mods_add_paths', { files }), [run]);
  const dragging = useFileDrop(!managed, onDrop);

  // 서버 인스턴스: 모드는 서버 목록이 정한다. 목록은 여기서 바로 보여 주고(읽기 전용),
  // 골라 쓰는 모드 켜고 끄기는 서버 모드 화면에서 한다. 그 화면은 "고른 인스턴스"를 보므로, 다른 인스턴스를 골라 둔 동안에는 바꾼다고 버튼에 적는다.
  if (managed) {
    const openServerMods = async () => {
      if (!selected) {
        const r = await invoke<{ ok: boolean; error?: string }>('instance_select', { id }).catch((e) => ({ ok: false, error: String(e) }));
        if (!r.ok) return setNote(r.error ?? '열지 못했어요.');
        await instanceChanged();
      }
      showPage('mods');
    };
    return (
      <div className="inst-panel inst-server-mods">
        <div className="inst-server-head">
          <p className="versions">이 인스턴스의 모드는 서버 목록이 정해요. 게임을 켤 때 서버와 같게 자동으로 받아요.</p>
          <span>
            <button className="outline-button" type="button" onClick={openServerMods} title={selected ? undefined : `'${inst.name}'로 바꾼 뒤 서버 모드 화면을 열어요`}>
              {selected ? '골라 쓰는 모드 켜고 끄기' : `'${inst.name}'로 바꾸고 켜고 끄기`}
            </button>
          </span>
        </div>
        {note && <p className="versions" role="status">{note}</p>}
        <ServerModList active getHint="플레이하면 자동으로 받아요" />
      </div>
    );
  }

  const q = query.trim().toLowerCase();
  const shown = (mods ?? []).filter((m) => !q || displayName(m).toLowerCase().includes(q) || m.file.toLowerCase().includes(q));
  const locked = working || busy;

  return (
    <div className={`inst-panel inst-mods${dragging ? ' dragging' : ''}`}>
      <div className="inst-pack-tools">
        <label className="search-box">
          <span className="icon" aria-hidden="true">
            {'\uE721'}
          </span>
          <input type="search" value={query} placeholder="설치된 모드 거르기" aria-label="설치된 모드 거르기" onChange={(e) => setQuery(e.target.value)} />
        </label>
        <button className="outline-button inst-primary" type="button" disabled={locked || inst.loader === 'vanilla'} title={inst.loader === 'vanilla' ? '바닐라 인스턴스에는 모드를 쓸 수 없어요. 버전 탭에서 모드 로더를 먼저 고르세요.' : 'Modrinth·CurseForge에서 이 버전에 맞는 모드를 찾아 받아요'} onClick={() => setFinding(true)}>
          모드 받기
        </button>
        {updateCount > 0 && (
          <button className="outline-button" type="button" disabled={locked} onClick={updateAll}>
            모두 업데이트 ({updateCount})
          </button>
        )}
        {/* 자주 안 쓰는 일은 ⋯ 메뉴로 (버튼 줄이 붐비지 않게) */}
        <span className="inst-tools">
          <CardMenu
            items={[
              { label: '파일에서 추가', disabled: locked, onClick: () => run('inst_mods_add', {}) },
              ...(updateCount > 0 ? [] : [{ label: '업데이트 확인 (Modrinth 모드만)', disabled: locked || checking || !mods?.length, onClick: checkUpdates }]),
              { label: '모드 폴더 열기', onClick: () => invoke('inst_mods_open_folder', { id }) },
            ]}
          />
        </span>
      </div>
      <p className="versions inst-note" role="status">
        {note || (mods ? (mods.length ? `${mods.length}개 · .jar 파일을 이 창으로 끌어다 놓아도 추가돼요.` : '') : '모드 목록을 읽는 중...')}
      </p>
      {mods && mods.length === 0 && <p className="versions">설치된 모드가 없어요. 모드 받기로 찾아 받거나, .jar 파일을 이 창으로 끌어다 놓아 보세요.</p>}
      {shown.length > 0 && (
        <div className="mod-card">
          <ul className="mod-list">
            {shown.map((m) => (
              <li key={m.file} className={m.enabled ? 'mod-row' : 'mod-row mod-off'} title={m.file}>
                <ModIconBox mod={{ icon: m.icon }} className="" glyph={GLYPH.box} />
                <div className="mod-main">
                  <NameEl text={displayName(m)} />
                  <div className="mod-desc">{[m.version, m.authors].filter(Boolean).join(' · ') || m.file}</div>
                </div>
                <div className="mod-status">
                  <span className="mod-size">{formatSize(m.size)}</span>
                </div>
                {updates[m.file] && (
                  <button className="outline-button" type="button" disabled={locked} title="새 버전으로 바꿔요. 옛 파일은 휴지통으로 가요." onClick={() => updateOne(m.file)}>
                    새 버전 {updates[m.file].number}
                    {updates[m.file].type !== 'release' ? ` (${updates[m.file].type === 'beta' ? '베타' : '알파'})` : ''}
                  </button>
                )}
                <RowSwitch
                  checked={m.enabled}
                  label={`${displayName(m)} 켜기`}
                  disabled={locked}
                  onChange={(on) => run('inst_mod_set_enabled', { fileName: m.file, enabled: on }, on ? '켰어요. 다음에 게임을 켤 때부터 적용돼요.' : '껐어요. 지우지 않고 파일 이름만 바꿨어요.')}
                />
                <button className="icon-button" type="button" title="휴지통으로 보내기" aria-label={`${displayName(m)} 지우기`} disabled={locked} onClick={() => run('inst_mod_delete', { fileName: m.file }, '휴지통으로 보냈어요. 필요하면 휴지통에서 되돌릴 수 있어요.')}>
                  <Icon glyph={GLYPH.trash} />
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      <FindDialog open={finding} inst={inst} kind="mods" onClose={() => setFinding(false)} onInstalled={(r) => apply(r)} />
    </div>
  );
}
