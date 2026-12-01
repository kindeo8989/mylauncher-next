// 새 인스턴스 직접 만들기 창: 이름을 적고 마인크래프트 버전과 모드 로더(버전)를 고른다. 모드팩 찾기·파일 불러오기는 인스턴스 화면 위쪽 버튼에 있다.
import { useState } from 'react';
import { invoke } from '../../lib/tauri';
import type { ListResult } from './types';
import { useDialog } from './parts';
import { VersionFields, useVersionPicker } from './VersionPicker';
import { useInstances } from '../../lib/instancesStore';
import { showToast } from '../../lib/toast';
import { addServer, openFind, openNewInstance } from '../../lib/playFlow';

// ---- 새 인스턴스 만들기 ----
export function CreateDialog({ open, onClose, onCreated }: { open: boolean; onClose: () => void; onCreated: (r: ListResult) => void }) {
  const ref = useDialog(open);
  const { list } = useInstances();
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
        {/* 만드는 방법: 직접 만들기(이 창) / 모드팩 찾기 / 파일 불러오기 / (없으면) RPG 서버 추가 */}
        <div className="new-ways" role="group" aria-label="만드는 방법">
          <button type="button" className="on" aria-pressed="true">
            <strong>
              <span className="icon" aria-hidden="true">{''}</span>직접 만들기
            </strong>
            <span>버전과 모드 로더를 골라요</span>
          </button>
          <button
            type="button"
            onClick={() => {
              onClose();
              openFind({ kind: 'modpacks' });
            }}
          >
            <strong>
              <span className="icon" aria-hidden="true">{''}</span>모드팩 찾기
            </strong>
            <span>마켓에서 골라 설치해요</span>
          </button>
          <button
            type="button"
            onClick={() => {
              onClose();
              openNewInstance('import');
            }}
          >
            <strong>
              <span className="icon" aria-hidden="true">{''}</span>파일 불러오기
            </strong>
            <span>.mrpack · .zip</span>
          </button>
          {!list.some((i) => i.managed) && (
            <button
              type="button"
              onClick={async () => {
                const err = await addServer();
                if (err) return setMsg(err);
                onClose();
                showToast('RPG 서버를 추가했어요.');
              }}
            >
              <strong>
                <span className="icon" aria-hidden="true">{'\uE774'}</span>RPG 서버
              </strong>
              <span>추천 서버 추가하기</span>
            </button>
          )}
        </div>
        <label className="inst-field">
          <span>이름</span>
          <input className="text-input" value={name} maxLength={60} placeholder="예: 친구들과 바닐라" onChange={(e) => setName(e.target.value)} />
        </label>
        <VersionFields p={p} />
        <p className="versions inst-note" role="status">
          {status}
        </p>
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
