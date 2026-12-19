// 새 인스턴스 직접 만들기 창: 이름을 적고 마인크래프트 버전과 모드 로더(버전)를 고른다. 모드팩 찾기·파일 불러오기는 인스턴스 화면 위쪽 버튼에 있다.
import { useRef, useState, type ChangeEvent, type FormEvent } from 'react';
import { invoke } from '../../../lib/tauri';
import { loaderLabel, type ListResult } from '../types';
import { useDialog } from '../parts';
import { VersionFields, useVersionPicker } from '../VersionPicker';
import { useInstances } from '../../../lib/instances/instancesStore';
import { showToast } from '../../../lib/toast';
import { addServer, openFind, openImportLocal, openNewInstance, openShareInstall } from '../../../lib/play/playFlow';

// ---- 새 인스턴스 만들기 ----
export function CreateDialog({ open, onClose, onCreated }: { open: boolean; onClose: () => void; onCreated: (r: ListResult) => void }) {
  const ref = useDialog(open);
  const { list } = useInstances();
  const [name, setName] = useState('');
  const p = useVersionPicker(open);
  const [msg, setMsg] = useState(''); // 만들기 실패 안내
  const [busy, setBusy] = useState(false);
  const making = useRef(false); // 두 번 만들기 방지 (busy는 다음 그림부터 보여서)

  const [icon, setIcon] = useState(''); // 직접 고른 사진 (128px로 줄인 data 주소)
  const fileRef = useRef<HTMLInputElement>(null);

  // 고른 사진을 가운데 정사각형으로 잘라 128px로 줄인다 (파일이 커도 저장은 작게)
  const pickPicture = (e: ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    e.target.value = '';
    if (!f) return;
    const url = URL.createObjectURL(f);
    const img = new Image();
    img.onload = () => {
      const side = Math.min(img.width, img.height);
      const c = document.createElement('canvas');
      c.width = c.height = 128;
      c.getContext('2d')?.drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, 128, 128);
      setIcon(c.toDataURL('image/webp', 0.85));
      URL.revokeObjectURL(url);
    };
    img.onerror = () => {
      URL.revokeObjectURL(url);
      setMsg('이 사진은 열 수 없어요. png·jpg·webp 파일을 골라 주세요.');
    };
    img.src = url;
  };

  const ready = p.complete && !busy;
  // 이름을 비워 두면 고른 버전으로 짓는다 ("바닐라 26.3")
  const autoName = p.mc ? `${p.loader === 'vanilla' ? '바닐라' : loaderLabel(p.loader)} ${p.mc}` : '';
  // 만들기가 왜 안 눌리는지 한 줄로 알려 준다 (받는 중 안내가 있으면 그것을 먼저 보여 준다)
  const status = msg || p.status;

  const create = async () => {
    if (making.current) return;
    making.current = true;
    setBusy(true);
    setMsg('');
    try {
      const r = await invoke<ListResult>('instance_create', { name: name.trim() || autoName, mcVersion: p.mc, loader: p.loader, loaderVersion: p.loader === 'vanilla' ? '' : p.lv, icon: icon || null });
      if (!r.ok) return setMsg(r.error ?? '만들지 못했어요.');
      setName('');
      setIcon('');
      onCreated(r);
      onClose();
    } catch (e) {
      setMsg(String(e));
    } finally {
      making.current = false;
      setBusy(false);
    }
  };

  // 이름 칸에서 Enter로도 만든다. 버전 찾기 칸의 Enter는 만들지 않는다
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (ready) void create();
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog" aria-labelledby="inst-create-title" onClose={onClose}>
      <form className="notice-dialog-body" onSubmit={submit} onKeyDown={(e) => e.key === 'Enter' && e.target instanceof HTMLInputElement && e.target.type === 'search' && e.preventDefault()}>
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
          <button
            type="button"
            onClick={() => {
              onClose();
              openImportLocal();
            }}
          >
            <strong>
              <span className="icon" aria-hidden="true">{''}</span>다른 런처
            </strong>
            <span>CurseForge · Modrinth · 프리즘</span>
          </button>
          <button
            type="button"
            onClick={() => {
              onClose();
              openShareInstall();
            }}
          >
            <strong>
              <span className="icon" aria-hidden="true">{''}</span>공유 코드
            </strong>
            <span>친구가 준 코드로 설치</span>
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
        {/* 이름(왼쪽)과 버전(오른쪽)을 나란히 두어 스크롤 없이 한 화면에 들어오게 한다 */}
        <div className="inst-form">
          <div className="inst-top inst-span">
            <button type="button" className="inst-pic" onClick={() => fileRef.current?.click()} aria-label={icon ? '인스턴스 사진 바꾸기' : '인스턴스 사진 고르기'} title="사진 고르기">
              {icon ? (
                <img src={icon} alt="" draggable={false} />
              ) : (
                <svg viewBox="0 0 24 24" width="28" height="28" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                  <rect x="3" y="3" width="18" height="18" rx="4" />
                  <circle cx="9" cy="9" r="1.8" />
                  <path d="m21 15-4.5-4.5L8 19" />
                </svg>
              )}
            </button>
            {icon && (
              <button type="button" className="inst-pic-clear" onClick={() => setIcon('')} aria-label="사진 지우기" title="사진 지우기">
                ×
              </button>
            )}
            <input ref={fileRef} type="file" accept="image/png,image/jpeg,image/webp" hidden onChange={pickPicture} />
            <label className="inst-field">
              <span>이름</span>
              <input className="text-input" value={name} maxLength={60} placeholder={autoName || '예: 친구들과 바닐라'} onChange={(e) => setName(e.target.value)} />
            </label>
          </div>
          <VersionFields p={p} />
        </div>
        <div className="logout-foot">
          <p className="versions foot-note" role="status">
            {status}
          </p>
          <button className="secondary-button" type="button" onClick={onClose}>
            취소
          </button>
          <button className="outline-button inst-primary" type="submit" disabled={!ready}>
            만들기
          </button>
        </div>
      </form>
    </dialog>
  );
}
