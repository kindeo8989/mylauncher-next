// 새 인스턴스 만들기 창: 이름을 적고 마인크래프트 버전과 모드 로더(버전)를 고른다. 아래쪽에서 모드팩 찾기·파일 불러오기로도 인스턴스를 만들 수 있다.
import { useState } from 'react';
import { invoke } from '../../lib/tauri';
import type { ListResult } from './types';
import { useDialog } from './parts';
import { VersionFields, useVersionPicker } from './VersionPicker';

// ---- 새 인스턴스 만들기 ----
export function CreateDialog({ open, onClose, onCreated, onFindPack, onImportFile, packBusy }: { open: boolean; onClose: () => void; onCreated: (r: ListResult) => void; onFindPack: () => void; onImportFile: () => void; packBusy: boolean }) {
  const ref = useDialog(open);
  const [name, setName] = useState('');
  const p = useVersionPicker(open);
  const [msg, setMsg] = useState(''); // 만들기 실패 안내
  const [busy, setBusy] = useState(false);

  const ready = name.trim() !== '' && p.complete && !busy;
  // 만들기가 왜 안 눌리는지 한 줄로 알려 준다 (받는 중 안내가 있으면 그것을 먼저 보여 준다)
  const status = msg || p.status || (name.trim() === '' ? '이름을 적으면 만들 수 있어요.' : '');

  const create = async () => {
    setBusy(true);
    setMsg('');
    try {
      const r = await invoke<ListResult>('instance_create', { name, mcVersion: p.mc, loader: p.loader, loaderVersion: p.loader === 'vanilla' ? '' : p.lv });
      if (!r.ok) return setMsg(r.error ?? '만들지 못했어요.');
      setName('');
      onCreated(r);
      onClose();
    } catch (e) {
      setMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog" aria-labelledby="inst-create-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="inst-create-title">새 인스턴스</h2>
        <label className="inst-field">
          <span>이름</span>
          <input className="text-input" value={name} maxLength={60} placeholder="예: 친구들과 바닐라" onChange={(e) => setName(e.target.value)} />
        </label>
        <VersionFields p={p} />
        <p className="versions inst-note" role="status">
          {status}
        </p>
        <div className="inst-create-pack">
          <span className="versions">모드팩으로 만들 수도 있어요</span>
          <div className="inst-create-pack-buttons">
            <button className="outline-button" type="button" disabled={packBusy} title="Modrinth·CurseForge·FTB에서 모드팩을 골라 바로 설치해요" onClick={() => { onClose(); onFindPack(); }}>
              모드팩 찾기
            </button>
            <button className="outline-button" type="button" disabled={packBusy} title=".mrpack, CurseForge zip, 프리즘 런처에서 내보낸 zip을 열어요" onClick={() => { onClose(); onImportFile(); }}>
              파일 불러오기
            </button>
          </div>
        </div>
        <div className="logout-foot">
          <button className="secondary-button" type="button" onClick={onClose}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" disabled={!ready} onClick={create}>
            만들기
          </button>
        </div>
      </div>
    </dialog>
  );
}
