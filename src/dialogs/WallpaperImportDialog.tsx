// Wallpaper Engine에서 가져오기 창 (전체 설정 › 홈 배경). 동영상형만 고를 수 있고, 나머지는 이유와 함께 흐리게 보인다.
// 화면은 경로를 모른다: Rust(home/wallpaper_engine.rs)가 마지막으로 찾은 목록의 번호만 보낸다.
import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { bgCommand } from '../lib/settings/backgroundStore';
import { formatBytes } from '../lib/format';
import { saveSettings } from '../lib/settings/settingsStore';
import { inTauri, invoke } from '../lib/tauri';
import { showToast } from '../lib/toast';
import { closeDialog } from '../lib/ui';

// Rust가 보내는 모양
interface WeItem {
  id: number;
  title: string;
  type: 'video' | 'scene' | 'web' | 'application' | 'other';
  supported: boolean;
  reason: string | null;
  size: number;
  imported: boolean;
}
interface WeResult {
  ok: boolean;
  error?: string;
  canceled?: boolean;
  items?: WeItem[];
}

const TYPE_LABEL: Record<WeItem['type'], string> = { video: '동영상', scene: '장면', web: '웹', application: '프로그램', other: '기타' };

// 화면에 보일 때만 미리보기를 읽는다 (수백 개일 수 있다)
function Preview({ id }: { id: number }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    let alive = true;
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      invoke<string | null>('bg_we_preview', { id })
        .then((url) => alive && setSrc(url))
        .catch(() => {});
    });
    seen.observe(el);
    return () => {
      alive = false;
      seen.disconnect();
    };
  }, [id]);
  return <span className="we-thumb" ref={ref}>{src && <img src={src} alt="" draggable={false} />}</span>;
}

export default function WallpaperImportDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [items, setItems] = useState<WeItem[] | null>(null); // null이면 찾는 중
  const [scanSeq, setScanSeq] = useState(0); // 새로 찾으면 미리보기도 다시 읽는다
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState('');
  const [ask, setAsk] = useState<{ id: string; name: string } | null>(null); // 하나 가져왔을 때 "배경으로 할까요?"

  const show = (list: WeItem[]) => {
    setItems(list);
    setScanSeq((n) => n + 1);
    setPicked(new Set());
  };
  const scan = async () => {
    const r = await invoke<WeResult>('bg_we_scan').catch((e): WeResult => ({ ok: false, error: String(e) }));
    if (!r.ok) showToast(r.error ?? '찾지 못했어요.', true);
    show(r.items ?? []);
  };

  useEffect(() => {
    const d = dialog.current;
    if (!d) return;
    if (open && !d.open) {
      setItems(null);
      setQuery('');
      setAsk(null);
      d.showModal();
      void scan();
    }
    if (!open && d.open) closeDialog(d);
  }, [open]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!inTauri || !open) return;
    const off = listen<{ name: string; index: number; count: number; percent: number }>('bg:progress', (e) => {
      const p = e.payload;
      setBusy((b) => (b ? `${p.name} 가져오는 중… ${p.count > 1 ? `${p.index}/${p.count} · ` : ''}${p.percent}%` : b));
    });
    return () => {
      off.then((f) => f());
    };
  }, [open]);

  const pickFolder = async () => {
    const r = await invoke<WeResult>('bg_we_pick_folder').catch((e): WeResult => ({ ok: false, error: String(e) }));
    if (r.ok && r.items) show(r.items);
    else if (!r.canceled) showToast(r.error ?? '폴더를 읽지 못했어요.', true);
  };

  const run = async () => {
    setBusy('가져오는 중…');
    const r = await bgCommand('bg_we_import', { ids: [...picked] });
    setBusy('');
    const added = r.added ?? [];
    if (!r.ok || !added.length) return;
    const one = added.length === 1 ? r.items?.find((i) => i.id === added[0]) : undefined;
    setItems((list) => list?.map((i) => (picked.has(i.id) ? { ...i, imported: true } : i)) ?? null);
    setPicked(new Set());
    if (one) setAsk({ id: one.id, name: one.name });
    else showToast(`배경 ${added.length}개를 가져왔어요.`);
  };

  const use = () => {
    if (!ask) return;
    void saveSettings({ homeBg: ask.id }, { label: `홈 배경: ${ask.name}` });
    onClose();
  };
  const toggle = (id: number) =>
    setPicked((old) => {
      const next = new Set(old);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const q = query.trim().toLowerCase();
  const shown = items?.filter((i) => i.title.toLowerCase().includes(q)) ?? [];

  return (
    <dialog ref={dialog} className="notice-dialog inst-dialog we-dialog" aria-labelledby="we-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="we-title">Wallpaper Engine에서 가져오기</h2>
        <p className="versions">동영상형 배경을 런처로 복사해요. Wallpaper Engine에서 받은 배경은 이 PC에서만 써요.</p>
        {items === null ? (
          <p className="versions" role="status">
            배경을 찾는 중…
          </p>
        ) : !items.length ? (
          <p className="we-none">Wallpaper Engine을 찾지 못했어요. 배경이 있는 폴더를 직접 골라 주세요.</p>
        ) : (
          <>
            <input className="text-input" type="search" placeholder="이름으로 찾기" aria-label="이름으로 찾기" value={query} onChange={(e) => setQuery(e.target.value)} />
            <div className="we-grid" key={scanSeq}>
              {shown.map((i) => {
                const can = i.supported && !i.imported;
                return (
                  <button key={i.id} type="button" className={`we-item${picked.has(i.id) ? ' on' : ''}${can ? '' : ' off'}`} aria-pressed={picked.has(i.id)} disabled={!can || Boolean(busy)} onClick={() => toggle(i.id)}>
                    <Preview id={i.id} />
                    <span className="we-name" title={i.title}>
                      {i.title}
                    </span>
                    <span className="we-note">
                      {i.imported ? '가져옴' : (i.reason ?? `${TYPE_LABEL[i.type]} · ${formatBytes(i.size)}`)}
                    </span>
                  </button>
                );
              })}
              {!shown.length && <p className="versions">맞는 배경이 없어요.</p>}
            </div>
          </>
        )}
        {busy && (
          <p className="versions" role="status">
            {busy}
          </p>
        )}
        {ask ? (
          <div className="we-actions" role="alertdialog" aria-label="배경으로 쓰기">
            <span className="we-ask">'{ask.name}'을(를) 가져왔어요. 지금 홈 배경으로 할까요?</span>
            <button type="button" className="outline-button" onClick={() => setAsk(null)}>
              나중에
            </button>
            <button type="button" className="outline-button" onClick={use}>
              배경으로 하기
            </button>
          </div>
        ) : (
          <div className="we-actions">
            <button type="button" className="outline-button" disabled={Boolean(busy)} onClick={pickFolder}>
              폴더 직접 고르기
            </button>
            <span className="we-space" />
            <button type="button" className="outline-button" onClick={onClose}>
              닫기
            </button>
            <button type="button" className="outline-button" disabled={!picked.size || Boolean(busy)} onClick={run}>
              {picked.size ? `${picked.size}개 가져오기` : '가져오기'}
            </button>
          </div>
        )}
      </div>
    </dialog>
  );
}
