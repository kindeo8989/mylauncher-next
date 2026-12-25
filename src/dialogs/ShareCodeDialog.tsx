// "공유 코드로 설치" 창: 친구가 알려 준 코드(ML1-…)를 붙여 넣으면 모드팩 이름·버전을 확인해 보여 주고, 설치를 누르면 기존 모드팩 설치 흐름을 쓴다.
// 코드 검사는 Rust(packs/share.rs)가 한다. 새 인스턴스 창의 버튼이 playFlow.openShareInstall()로 연다.
// 초대 링크(mylauncher://pack/…, Rust packs/invite.rs)를 누르면 코드를 채운 채로 열고 바로 확인한다. 설치는 사용자가 [설치]를 눌러야 한다.
import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { openNewInstance, packStarted } from '../lib/play/playFlow';
import { inTauri, invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import { getInstances } from '../lib/instances/instancesStore';
import { samePackLine, samePackNames } from '../pages/find/installConfirm';
import { closeDialog } from '../lib/ui';
import { offerWakeInvite, type WakeInvite } from '../lib/play/serverWake';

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

// 초대 링크에서 온 값 (Rust packs/invite.rs parse_link)
interface Invite {
  kind?: 'pack';
  code: string;
  server: string | null;
  back?: boolean; // 새 인스턴스 창에서 열었다 → [뒤로]
  home?: boolean; // 홈의 모드팩 카드에서 열었다 (초대 링크 문구는 쓰지 않는다)
}

export default function ShareCodeDialog() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [code, setCode] = useState('');
  const [found, setFound] = useState<Found | null>(null);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const [checked, setChecked] = useState(''); // found가 확인된 코드
  const [invite, setInvite] = useState<Invite | null>(null);
  const [back, setBack] = useState(false);
  const seq = useRef(0); // 확인 요청 번호표: 코드를 고치거나 창을 다시 열면 옛 결과를 버린다

  const check = useCallback(async (text: string) => {
    const mine = ++seq.current;
    setBusy(true);
    setMessage('');
    setFound(null);
    try {
      const r = await invoke<Found>('packs_decode_share', { code: text });
      if (mine !== seq.current) return;
      if (!r.ok) setMessage(r.error ?? '코드를 확인하지 못했어요.');
      else {
        setFound(r);
        setChecked(text.trim());
      }
    } catch (e) {
      if (mine === seq.current) setMessage(String(e));
    } finally {
      if (mine === seq.current) setBusy(false);
    }
  }, []);

  useEffect(() => {
    const open = (e: Event) => {
      const inv = (e as CustomEvent<Invite | undefined>).detail ?? null;
      seq.current++;
      setCode(inv?.code ?? '');
      setInvite(inv && !inv.home ? inv : null);
      setBack(Boolean(inv?.back));
      setFound(null);
      setMessage('');
      setBusy(false);
      if (!dialog.current?.open) dialog.current?.showModal();
      if (inv?.code) void check(inv.code); // 링크·홈 카드로 왔으면 바로 이름·버전을 확인한다 (설치는 하지 않는다)
    };
    window.addEventListener('mylauncher:share-install', open);
    return () => window.removeEventListener('mylauncher:share-install', open);
  }, [check]);

  // 초대 링크: 켜면서 받은 것은 한 번 가져오고, 켜져 있는 동안 받은 것은 이벤트로 온다
  useEffect(() => {
    if (!inTauri) return;
    // 서버 켜 달라고 하기 링크(Q)는 따로 묻는다 (lib/play/serverWake.ts)
    const show = (inv: Invite | WakeInvite | null) => {
      if (inv?.kind === 'wake') return offerWakeInvite(inv);
      if (inv?.code) window.dispatchEvent(new CustomEvent('mylauncher:share-install', { detail: inv }));
    };
    invoke<Invite | WakeInvite | null>('invite_take').then(show, () => {});
    const off = listen<Invite | WakeInvite>('mylauncher:invite', (e) => {
      void invoke('invite_take').catch(() => {}); // 기억해 둔 것은 비운다 (같은 링크를 두 번 띄우지 않게)
      show(e.payload);
    });
    return () => {
      void off.then((f) => f());
    };
  }, []);

  const install = async () => {
    if (!found || checked !== code.trim()) return; // 화면에 적힌 코드로 확인된 결과만 설치한다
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

  const have = found ? samePackNames(getInstances().list, found.provider, found.projectId) : [];
  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog" aria-labelledby="share-title">
      <div className="notice-dialog-body">
        <h2 id="share-title">{invite ? '친구가 보낸 초대 링크예요' : '공유 코드로 설치'}</h2>
        <p className="versions">{invite ? '아래 모드팩을 설치할까요? [설치]를 눌러야 설치해요. 모르는 사람이 보낸 링크라면 닫아 주세요.' : '친구가 보내 준 코드(ML1-로 시작)를 붙여 넣으세요. 이름과 버전을 확인한 뒤에 설치해요.'}</p>
        <label className="inst-field">
          <span>공유 코드</span>
          <input
            className="text-input mono"
            value={code}
            placeholder="ML1-…"
            autoFocus
            spellCheck={false}
            onChange={(e) => {
              seq.current++;
              setBusy(false);
              setCode(e.target.value);
              setInvite(null);
              setFound(null);
              setMessage('');
            }}
            onKeyDown={(e) => e.key === 'Enter' && code.trim() && !busy && (found ? install() : check(code))}
          />
        </label>
        {found && (
          <p className="versions m-step" role="status">
            <b>{found.title}</b> · {found.versionName || '버전'} · {PROVIDER[found.provider] ?? found.provider}
            {found.mc?.length ? ` · 마인크래프트 ${found.mc.slice(0, 2).join(', ')}` : ''}
          </p>
        )}
        {have.length > 0 && <p className="versions">{samePackLine(have)}</p>}
        {invite?.server && (
          <p className="versions">
            같이 할 서버: <b>{invite.server}</b>{' '}
            <button type="button" className="link-button" onClick={() => window.launcher.copyText(invite.server!).then(() => showToast('서버 주소를 복사했어요. 게임의 멀티플레이에 붙여 넣으세요.'))}>
              주소 복사
            </button>
          </p>
        )}
        {message && (
          <p className="versions bad" role="alert">
            {message}
          </p>
        )}
        <div className="logout-foot">
          {back && (
            <button
              className="secondary-button"
              type="button"
              disabled={busy}
              onClick={() => {
                void closeDialog(dialog.current!);
                openNewInstance('create');
              }}
            >
              뒤로
            </button>
          )}
          <button className="secondary-button" type="button" disabled={busy} onClick={() => closeDialog(dialog.current!)}>
            취소
          </button>
          {found ? (
            <button className="outline-button inst-primary" type="button" disabled={busy} onClick={install}>
              설치
            </button>
          ) : (
            <button className="outline-button inst-primary" type="button" disabled={busy || !code.trim()} onClick={() => check(code)}>
              {busy ? '확인하는 중…' : '확인'}
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}
