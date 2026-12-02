// "공유 코드로 설치" 창: 친구가 알려 준 코드(ML1-…)를 붙여 넣으면 모드팩 이름·버전을 확인해 보여 주고, 설치를 누르면 기존 모드팩 설치 흐름을 쓴다.
// 코드 검사는 Rust(packs/share.rs)가 한다. 새 인스턴스 창의 버튼이 playFlow.openShareInstall()로 연다.
import { useEffect, useRef, useState } from 'react';
import { packStarted } from '../lib/playFlow';
import { invoke } from '../lib/tauri';
import { closeDialog } from '../lib/ui';

interface Found {
  ok: boolean;
  error?: string;
  provider: string;
  projectId: string;
  versionId: string;
  title: string;
  versionName: string;
  mc?: string[];
  loaders?: string[];
}

const PROVIDER: Record<string, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge', ftb: 'FTB' };

export default function ShareCodeDialog() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [code, setCode] = useState('');
  const [found, setFound] = useState<Found | null>(null);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const open = () => {
      setCode('');
      setFound(null);
      setMessage('');
      setBusy(false);
      if (!dialog.current?.open) dialog.current?.showModal();
    };
    window.addEventListener('mylauncher:share-install', open);
    return () => window.removeEventListener('mylauncher:share-install', open);
  }, []);

  const check = async () => {
    setBusy(true);
    setMessage('');
    setFound(null);
    try {
      const r = await invoke<Found>('packs_decode_share', { code });
      if (!r.ok) setMessage(r.error ?? '코드를 확인하지 못했어요.');
      else setFound(r);
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };

  const install = async () => {
    if (!found) return;
    setBusy(true);
    try {
      const r = await invoke<{ ok: boolean; error?: string }>('packs_install', { provider: found.provider, projectId: found.projectId, versionId: found.versionId, title: found.title, icon: null });
      if (!r.ok) return setMessage(r.error ?? '설치를 시작하지 못했어요.');
      await closeDialog(dialog.current!);
      packStarted(found.title, null);
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog" aria-labelledby="share-title">
      <div className="notice-dialog-body">
        <h2 id="share-title">공유 코드로 설치</h2>
        <p className="versions">친구가 보내 준 코드(ML1-로 시작)를 붙여 넣으세요. 이름과 버전을 확인한 뒤에 설치해요.</p>
        <label className="inst-field">
          <span>공유 코드</span>
          <input
            className="text-input mono"
            value={code}
            placeholder="ML1-…"
            autoFocus
            spellCheck={false}
            onChange={(e) => {
              setCode(e.target.value);
              setFound(null);
              setMessage('');
            }}
            onKeyDown={(e) => e.key === 'Enter' && code.trim() && !busy && (found ? install() : check())}
          />
        </label>
        {found && (
          <p className="versions m-step" role="status">
            <b>{found.title}</b> · {found.versionName || '버전'} · {PROVIDER[found.provider] ?? found.provider}
            {found.mc?.length ? ` · 마인크래프트 ${found.mc.slice(0, 2).join(', ')}` : ''}
          </p>
        )}
        {message && (
          <p className="versions bad" role="alert">
            {message}
          </p>
        )}
        <div className="logout-foot">
          <button className="secondary-button" type="button" disabled={busy} onClick={() => closeDialog(dialog.current!)}>
            취소
          </button>
          {found ? (
            <button className="outline-button inst-primary" type="button" disabled={busy} onClick={install}>
              설치
            </button>
          ) : (
            <button className="outline-button inst-primary" type="button" disabled={busy || !code.trim()} onClick={check}>
              {busy ? '확인하는 중…' : '확인'}
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}
