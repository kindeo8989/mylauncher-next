// 스킨 고르는 화면 (K, Rust account/skin_change.rs). 창(dialogs/SkinDialog)과 설정 › 계정의 스킨 칸이 같이 쓴다. 왼쪽은 고른 스킨을 입체로(SkinModel, 끌어서 돌리기·휠로 크게), 오른쪽은 고를 것들:
//  - 내 스킨: [PNG 올리기], 지금 쓰는 스킨(✓), 방금 올린 그림, 최근에 적용한 스킨 12개
//  - 기본 스킨: 마인크래프트 jar 안의 9개 (팔 모양을 바꾸면 그 모양의 그림으로)
// 고르기만 해서는 아무것도 바뀌지 않고, [적용]을 눌러야 지금 계정의 스킨이 바뀐다.
import { useEffect, useState, useSyncExternalStore } from 'react';
import { Ico } from './Ico';
import SkinModel from './SkinModel';
import { getAccount, subscribeAccount, updateSkin } from '../lib/accountStore';
import { drawSkin } from '../lib/skin';
import { confirmRequests } from '../lib/play/playDialogs';
import { invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';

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
  name?: string; // 옛 기록에는 없다
  dataUrl: string;
}
interface DefaultSkin {
  id: string; // steve, alex …
  name: string;
  variant: Variant; // 보통 쓰는 팔 모양
  wide: string; // dataUrl
  slim: string;
}
type Sel =
  | { kind: 'current' }
  | { kind: 'file'; path: string; url: string; name: string; v: Variant }
  | { kind: 'recent'; id: string }
  | { kind: 'default'; id: string };

function Flat({ url, slim }: { url: string; slim: boolean }) {
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  useEffect(() => {
    const i = new Image();
    i.onload = () => setImg(i);
    i.src = url;
  }, [url]);
  return (
    <canvas
      className="skin-flat"
      width="16"
      height="32"
      aria-hidden="true"
      ref={(c) => {
        if (c && img) drawSkin(c, img, slim);
      }}
    />
  );
}

const fileName = (p: string) => (p.split(/[\\/]/).pop() ?? '').replace(/\.png$/i, '') || '새 스킨';

// head: 위쪽 제목 줄을 보인다(창). inline: 설정 안에 놓을 때(버튼 모양만 설정 화면 것으로)
// openSeq: 올라갈 때마다 고른 것을 처음으로 되돌리고 목록을 다시 읽는다 (0이면 아직 안 열림). active: false면 돌리기를 멈춘다.
// onClose가 있으면 [닫기]를 보이고, 적용·되돌리기가 끝나면 onDone을 부른다 (창은 여기서 닫는다)
export default function SkinPanel({ openSeq, active, onClose, onDone, head, inline }: { openSeq: number; active: boolean; onClose?: () => void; onDone?: () => void | Promise<void>; head?: boolean; inline?: boolean }) {
  const { name, skin } = useSyncExternalStore(subscribeAccount, getAccount);
  const [sel, setSel] = useState<Sel>({ kind: 'current' });
  const [file, setFile] = useState<Extract<Sel, { kind: 'file' }> | null>(null);
  const [variant, setVariant] = useState<Variant>('classic');
  const [recent, setRecent] = useState<Recent[]>([]);
  const [defaults, setDefaults] = useState<DefaultSkin[]>([]);
  const [yaw, setYaw] = useState(-25);
  const [spin, setSpin] = useState(false);
  const [busy, setBusy] = useState(false);

  const load = () => {
    invoke<{ ok: boolean; list: Recent[] }>('skin_recent').then(
      (r) => setRecent(r.list ?? []),
      () => setRecent([]),
    );
    invoke<{ ok: boolean; list: DefaultSkin[] }>('skin_defaults').then(
      (r) => setDefaults(r.list ?? []),
      () => setDefaults([]),
    );
  };
  useEffect(() => {
    if (!openSeq) return;
    setSel({ kind: 'current' });
    setFile(null);
    setVariant(getAccount().skin?.slim ? 'slim' : 'classic');
    setYaw(-25);
    setBusy(false);
    load();
  }, [openSeq]);
  useEffect(() => {
    if (!active) setSpin(false);
  }, [active]);

  // [돌리기]: 천천히 한 바퀴씩. 창을 닫으면 멈춘다
  useEffect(() => {
    if (!spin) return;
    let raf = 0;
    let last = performance.now();
    const step = (t: number) => {
      setYaw((y) => y + (t - last) * 0.04);
      last = t;
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [spin]);

  const def = sel.kind === 'default' ? defaults.find((d) => d.id === sel.id) : undefined;
  const rec = sel.kind === 'recent' ? recent.find((r) => r.id === sel.id) : undefined;
  const url =
    sel.kind === 'current' ? (skin?.img.src ?? '') : sel.kind === 'file' ? sel.url : rec ? rec.dataUrl : def ? (variant === 'slim' ? def.slim : def.wide) : '';
  const selName = sel.kind === 'current' ? '지금 쓰는 스킨' : sel.kind === 'file' ? sel.name : (rec?.name ?? def?.name ?? '스킨');
  const canApply = !!name && !busy && sel.kind !== 'current' && !!url;

  const pick = async () => {
    const r = await invoke<Picked>('skin_pick').catch(() => ({ ok: false, error: '파일을 고르지 못했어요.' }) as Picked);
    if (!r.ok) return r.canceled ? undefined : showToast(r.error ?? '쓸 수 없는 파일이에요.', true);
    const f = { kind: 'file' as const, path: r.path!, url: r.dataUrl!, name: fileName(r.path!), v: (r.slim ? 'slim' : 'classic') as Variant };
    setFile(f);
    setSel(f);
    setVariant(r.slim ? 'slim' : 'classic');
  };

  const choose = (s: Sel, v: Variant) => {
    setSel(s);
    setVariant(v);
  };

  const run = async (cmd: 'skin_apply' | 'skin_reset', force = false) => {
    setBusy(true);
    try {
      const source = sel.kind === 'file' ? { path: sel.path } : sel.kind === 'recent' ? { recent: sel.id } : sel.kind === 'default' ? { default: sel.id } : null;
      const r = await invoke<{ ok: boolean; error?: string; cantKeep?: boolean }>(cmd, cmd === 'skin_apply' ? { source, variant } : { force });
      if (r.cantKeep) return void askReset(true);
      if (!r.ok) return showToast(r.error ?? '스킨을 바꾸지 못했어요.', true);
      showToast(cmd === 'skin_apply' ? '스킨을 바꿨어요. 게임·서버에는 다음 접속부터 보여요.' : '기본 스킨으로 되돌렸어요.');
      // 고른 것을 지금 스킨으로 돌리고 목록(최근 적용)을 다시 읽는다
      setSel({ kind: 'current' });
      setFile(null);
      load();
      await onDone?.();
      // 스킨 서버가 새 그림을 알려 주기까지 조금 걸릴 수 있다
      void updateSkin();
      setTimeout(() => void updateSkin(), 5000);
    } catch {
      showToast('스킨을 바꾸지 못했어요.', true);
    } finally {
      setBusy(false);
    }
  };

  // 되돌리기는 지금 스킨을 '내 스킨'에 남긴 뒤 한다. 남기지 못했으면(cantKeep) 그래도 할지 한 번 더 묻는다
  const askReset = async (force = false) => {
    while (document.querySelector('#confirm-dialog[open]')) await new Promise((r) => setTimeout(r, 100)); // 앞 확인 창이 다 닫힌 뒤에
    confirmRequests.open(
      force
        ? { title: '지금 스킨을 남겨 두지 못했어요', lines: ['그래도 되돌리면 지금 스킨은 런처에서 다시 고를 수 없어요. 스킨 파일이 따로 있는지 확인해 주세요.'], okLabel: '그래도 되돌리기', danger: true, onOk: () => void run('skin_reset', true) }
        : { title: '기본 스킨으로 되돌릴까요?', lines: ["지금 스킨은 '내 스킨' 목록에 남겨 둬서 다시 고를 수 있어요."], okLabel: '되돌리기', onOk: () => void run('skin_reset') },
    );
  };

  const card = (key: string, s: Sel, v: Variant, img: string, label: string, on: boolean, mark?: string) => (
    <button key={key} type="button" className="skin-card" aria-pressed={on} disabled={busy || !name} onClick={() => choose(s, v)}>
      <span className="skin-card-pic">
        <Flat url={img} slim={v === 'slim'} />
      </span>
      <span className="skin-card-name">
        {mark && <Ico g={''} />}
        <span title={label}>{label}</span>
      </span>
      {mark && <span className="sr-only">{mark}</span>}
    </button>
  );

  return (
    <>
        {head && (
          <div className="skin-head">
            <h2 id="skin-title">스킨</h2>
            <p className="versions">{name ? `${name} 계정 · 64×64 또는 64×32 PNG, 24KB까지` : '먼저 로그인해 주세요.'}</p>
          </div>
        )}
        <div className="skin-body">
          <section className="skin-view" aria-label="미리 보기">
            {url ? <SkinModel url={url} slim={variant === 'slim'} yaw={yaw} onYaw={setYaw} /> : <div className="sk-stage sk-empty versions">스킨을 골라 주세요</div>}
            <div className="skin-tools">
              <div className="sp-seg" role="group" aria-label="보는 방향">
                <button type="button" onClick={() => (setSpin(false), setYaw(-25))}>
                  앞
                </button>
                <button type="button" onClick={() => (setSpin(false), setYaw(155))}>
                  뒤
                </button>
                <button type="button" aria-pressed={spin} onClick={() => setSpin((s) => !s)}>
                  돌리기
                </button>
              </div>
              <div className="sp-seg" role="group" aria-label="팔 모양">
                <button type="button" aria-pressed={variant === 'classic'} disabled={busy || sel.kind === 'current'} onClick={() => setVariant('classic')}>
                  보통 팔
                </button>
                <button type="button" aria-pressed={variant === 'slim'} disabled={busy || sel.kind === 'current'} onClick={() => setVariant('slim')}>
                  얇은 팔
                </button>
              </div>
            </div>
          </section>
          <section className="skin-lib">
            <h3>내 스킨</h3>
            <div className="skin-grid">
              <button type="button" className="skin-card skin-up" disabled={busy || !name} onClick={pick}>
                <span className="skin-card-pic">
                  <Ico g={''} />
                </span>
                <span className="skin-card-name">PNG 올리기</span>
              </button>
              {skin && card('current', { kind: 'current' }, skin.slim ? 'slim' : 'classic', skin.img.src, '지금 스킨', sel.kind === 'current', '지금 쓰는 스킨')}
              {file && card('file', file, file.v, file.url, file.name, sel.kind === 'file')}
              {recent.map((r) => card(r.id, { kind: 'recent', id: r.id }, r.variant, r.dataUrl, r.name ?? '스킨', sel.kind === 'recent' && sel.id === r.id))}
            </div>
            {defaults.length > 0 && (
              <>
                <h3>기본 스킨</h3>
                <div className="skin-grid">
                  {defaults.map((d) =>
                    card(d.id, { kind: 'default', id: d.id }, d.variant, d.variant === 'slim' ? d.slim : d.wide, d.name, sel.kind === 'default' && sel.id === d.id),
                  )}
                </div>
              </>
            )}
          </section>
        </div>
        <div className="logout-foot skin-foot">
          <span className="skin-chosen" aria-live="polite">
            {selName}
          </span>
          <button type="button" className={inline ? 'sp-b' : 'secondary-button'} disabled={busy || !name} onClick={() => void askReset()}>
            기본 스킨으로 되돌리기
          </button>
          {onClose && (
            <button type="button" className={inline ? 'sp-b' : 'secondary-button'} disabled={busy} onClick={onClose}>
              닫기
            </button>
          )}
          <button type="button" className={inline ? 'sp-b strong' : 'outline-button inst-primary'} disabled={!canApply} onClick={() => run('skin_apply')}>
            {busy ? '보내는 중…' : '적용'}
          </button>
        </div>
    </>
  );
}
