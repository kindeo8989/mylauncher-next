// 관리 화면의 "리소스 팩"·"셰이더 팩" 탭: 이 인스턴스의 팩 폴더를 보고, 추가(zip)하고, 지운다(휴지통).
// 어떤 팩을 쓸지는 게임 안 옵션에서 고른다. 서버 모드로 관리하는 인스턴스는 안내만 보여 준다.
import { useCallback, useEffect, useState } from 'react';
import { invoke } from '../../lib/tauri';
import { formatSize } from '../../lib/format';
import { GLYPH, Icon, NameEl } from '../mods/helpers';
import type { InstPack, InstPacksResult, Instance, PackFolder } from './types';
import { useFileDrop } from './useFileDrop';
import { openFind } from '../../lib/playFlow';
import { CardMenu } from './parts';

const TEXT: Record<PackFolder, { title: string; empty: string }> = {
  resourcepacks: { title: '리소스 팩', empty: '리소스 팩이 없어요. 리소스 팩 받기로 찾아 받거나, .zip 팩을 이 창으로 끌어다 놓아 보세요.' },
  shaderpacks: { title: '셰이더 팩', empty: '셰이더 팩이 없어요. 셰이더 팩은 Iris·Oculus 같은 셰이더 모드가 있어야 쓸 수 있어요.' },
};

export function PacksTab({ inst, kind, busy }: { inst: Instance; kind: PackFolder; busy: boolean }) {
  const [packs, setPacks] = useState<InstPack[] | null>(null);
  const [query, setQuery] = useState('');
  const [note, setNote] = useState('');
  const [working, setWorking] = useState(false);
  const id = inst.id;

  const apply = useCallback((r: InstPacksResult, okNote?: string) => {
    if (r.canceled) return;
    if (!r.ok) return setNote(r.error ?? '바꾸지 못했어요.');
    setPacks(r.packs ?? []);
    const parts: string[] = [];
    if (r.added?.length) parts.push(`${r.added.length}개를 넣었어요.`);
    if (r.skipped?.length) parts.push(`건너뜀: ${r.skipped.join(' / ')}`);
    setNote(parts.join(' ') || okNote || '');
  }, []);

  const run = useCallback(
    async (cmd: string, args: Record<string, unknown>, okNote?: string) => {
      setWorking(true);
      try {
        apply(await invoke<InstPacksResult>(cmd, { id, kind, ...args }), okNote);
      } catch (e) {
        setNote(String(e));
      } finally {
        setWorking(false);
      }
    },
    [id, kind, apply],
  );

  // 찾기 화면에서 이 인스턴스에 받아 넣으면 목록을 다시 읽는다 (탭이 열린 채로 남아 있어서)
  const [filesTick, setFilesTick] = useState(0);
  useEffect(() => {
    const onFiles = (e: Event) => (e as CustomEvent<string>).detail === id && setFilesTick((n) => n + 1);
    window.addEventListener('mylauncher:inst-files', onFiles);
    return () => window.removeEventListener('mylauncher:inst-files', onFiles);
  }, [id]);
  useEffect(() => {
    let stale = false;
    invoke<InstPacksResult>('inst_packs_list', { id, kind })
      .then((r) => !stale && apply(r))
      .catch((e) => !stale && setNote(String(e)));
    return () => {
      stale = true;
    };
  }, [id, kind, apply, filesTick]);

  const onDrop = useCallback((files: string[]) => run('inst_packs_add_paths', { files }), [run]);
  const dragging = useFileDrop(true, onDrop);

  const q = query.trim().toLowerCase();
  const shown = (packs ?? []).filter((p) => !q || p.name.toLowerCase().includes(q));
  const locked = working || busy;

  return (
    <div className={`inst-panel inst-mods${dragging ? ' dragging' : ''}`}>
      <div className="inst-pack-tools">
        <label className="search-box">
          <span className="icon" aria-hidden="true">
            {''}
          </span>
          <input type="search" value={query} placeholder={`설치된 ${TEXT[kind].title} 거르기`} aria-label={`설치된 ${TEXT[kind].title} 거르기`} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <button className="outline-button inst-primary" type="button" disabled={locked} onClick={() => openFind({ kind: kind, id: inst.id })}>
          {TEXT[kind].title} 받기
        </button>
        <span className="inst-tools">
          <CardMenu
            items={[
              { label: '파일에서 추가', disabled: locked, onClick: () => run('inst_packs_add', {}) },
              { label: `${TEXT[kind].title} 폴더 열기`, onClick: () => invoke('inst_packs_open_folder', { id, kind }) },
            ]}
          />
        </span>
      </div>
      <p className="versions inst-note" role="status">
        {note || (packs ? (packs.length ? `${packs.length}개 · .zip 파일을 이 창으로 끌어다 놓아도 추가돼요.` : '') : '목록을 읽는 중...')}
      </p>
      {packs && packs.length === 0 && <p className="versions">{TEXT[kind].empty}</p>}
      {shown.length > 0 && (
        <div className="mod-card">
          <ul className="mod-list">
            {shown.map((p) => (
              <li key={p.name} className="mod-row" title={p.name}>
                <div className="mod-icon">
                  <Icon glyph={GLYPH.box} />
                </div>
                <div className="mod-main">
                  <NameEl text={p.name.replace(/\.zip$/i, '')} />
                  <div className="mod-desc">{p.server ? '서버가 받은 팩' : p.folder ? '폴더' : '.zip'}</div>
                </div>
                <div className="mod-status">
                  <span className="mod-size">{p.folder ? '' : formatSize(p.size)}</span>
                </div>
                <button className="icon-button" type="button" title={p.server ? '서버가 받은 팩이라 여기서 지울 수 없어요' : '휴지통으로 보내기'} aria-label={`${p.name} 지우기`} disabled={locked || p.server} onClick={() => run('inst_pack_delete', { name: p.name }, '휴지통으로 보냈어요. 필요하면 휴지통에서 되돌릴 수 있어요.')}>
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
