// 스킨 바꾸기 창 (K, Rust account/skin_change.rs): PNG를 고르면 앞모습 미리 보기 → 팔 모양(보통/얇은 팔) → [적용].
// 최근에 적용한 스킨 5개를 눌러 다시 고를 수 있고, [기본 스킨으로]로 되돌릴 수 있다. 지금 계정의 스킨만 바꾼다.
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { getAccount, subscribeAccount, updateSkin } from '../lib/accountStore';
import { drawSkin } from '../lib/skin';
import { invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import { closeDialog } from '../lib/ui';

type Variant = 'classic' | 'slim';
interface Picked {
  ok: boolean;
  canceled?: boolean;
  error?: string;
  path?: string;
  dataUrl?: string;
  slim?: boolean; // 그림을 보고 짐작한 팔 모양
}
interface Recent {
  id: string; // sha1
  variant: Variant;
  dataUrl: string;
}
type Source = { path: string } | { recent: string };

function Preview({ url, slim, size }: { url: string; slim: boolean; size: 'big' | 'small' }) {
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  useEffect(() => {
    const i = new Image();
    i.onload = () => setImg(i);
    i.src = url;
  }, [url]);
  return (
    <canvas
      className={`skin-prev ${size}`}
      width="16"
      height="32"
      aria-hidden="true"
      ref={(c) => {
        if (c && img) drawSkin(c, img, slim);
      }}
    />
  );
}

export default function SkinDialog() {
  const { skinSeq, name } = useSyncExternalStore(subscribeAccount, getAccount);
  const dialog = useRef<HTMLDialogElement>(null);
  const [source, setSource] = useState<Source | null>(null);
  const [url, setUrl] = useState('');
  const [variant, setVariant] = useState<Variant>('classic');
  const [recent, setRecent] = useState<Recent[]>([]);
  const [busy, setBusy] = useState(false);
  const chosenRecent = source && 'recent' in source ? source.recent : null;

  useEffect(() => {
    if (!skinSeq) return;
    setSource(null);
    setUrl('');
    setBusy(false);
    if (!dialog.current?.open) dialog.current?.showModal();
    invoke<{ ok: boolean; list: Recent[] }>('skin_recent').then(
      (r) => setRecent(r.list ?? []),
      () => setRecent([]),
    );
  }, [skinSeq]);

  const pick = async () => {
    const r = await invoke<Picked>('skin_pick').catch(() => ({ ok: false, error: '파일을 고르지 못했어요.' }) as Picked);
    if (!r.ok) return r.canceled ? undefined : showToast(r.error ?? '쓸 수 없는 파일이에요.', true);
    setSource({ path: r.path! });
    setUrl(r.dataUrl!);
    setVariant(r.slim ? 'slim' : 'classic');
  };

  const run = async (cmd: 'skin_apply' | 'skin_reset') => {
    setBusy(true);
    try {
      const r = await invoke<{ ok: boolean; error?: string }>(cmd, cmd === 'skin_apply' ? { source, variant } : {});
      if (!r.ok) return showToast(r.error ?? '스킨을 바꾸지 못했어요.', true);
      showToast(cmd === 'skin_apply' ? '스킨을 바꿨어요. 게임·서버에는 다음 접속부터 보여요.' : '기본 스킨으로 되돌렸어요.');
      await closeDialog(dialog.current!);
      // 스킨 서버가 새 그림을 알려 주기까지 조금 걸릴 수 있다
      void updateSkin();
      setTimeout(() => void updateSkin(), 5000);
    } catch {
      showToast('스킨을 바꾸지 못했어요.', true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog skin-dialog" aria-labelledby="skin-title">
      <div className="notice-dialog-body">
        <h2 id="skin-title">스킨 바꾸기</h2>
        <p className="versions">{name ? `지금 계정(${name})의 스킨을 바꿔요. 64×64 또는 64×32 PNG, 24KB까지예요.` : '먼저 로그인해 주세요.'}</p>
        <div className="skin-main">
          <div className="skin-stage">{url ? <Preview url={url} slim={variant === 'slim'} size="big" /> : <span className="versions">그림을 골라 주세요</span>}</div>
          <div className="skin-side">
            <button type="button" className="outline-button" disabled={busy || !name} onClick={pick}>
              PNG 파일 고르기
            </button>
            <fieldset className="skin-variant" disabled={busy || !url}>
              <legend>팔 모양</legend>
              <label>
                <input type="radio" name="skin-variant" checked={variant === 'classic'} onChange={() => setVariant('classic')} />
                보통 (4칸)
              </label>
              <label>
                <input type="radio" name="skin-variant" checked={variant === 'slim'} onChange={() => setVariant('slim')} />
                얇은 팔 (3칸)
              </label>
            </fieldset>
          </div>
        </div>
        {recent.length > 0 && (
          <div className="skin-recent">
            <small>최근 스킨</small>
            <div>
              {recent.map((r) => (
                <button
                  key={r.id}
                  type="button"
                  className={`skin-recent-item${chosenRecent === r.id ? ' on' : ''}`}
                  title="이 스킨 고르기"
                  disabled={busy || !name}
                  onClick={() => {
                    setSource({ recent: r.id });
                    setUrl(r.dataUrl);
                    setVariant(r.variant);
                  }}
                >
                  <Preview url={r.dataUrl} slim={r.variant === 'slim'} size="small" />
                </button>
              ))}
            </div>
          </div>
        )}
        <div className="logout-foot">
          <button type="button" className="secondary-button" disabled={busy || !name} onClick={() => run('skin_reset')}>
            기본 스킨으로
          </button>
          <button type="button" className="secondary-button" disabled={busy} onClick={() => closeDialog(dialog.current!)}>
            닫기
          </button>
          <button type="button" className="outline-button inst-primary" disabled={busy || !source || !name} onClick={() => run('skin_apply')}>
            {busy ? '보내는 중…' : '적용'}
          </button>
        </div>
      </div>
    </dialog>
  );
}
