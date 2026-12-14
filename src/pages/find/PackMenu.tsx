// 모드팩 상세 머리 오른쪽 위의 ⋯ 메뉴: 설치 · 링크 › (프로젝트 페이지·위키·…) · 모드팩 링크 복사.
// 링크는 packs_open_web_link로 연다: 정해진 사이트는 바로, 처음 보는 사이트(위키 등)는 한 번 묻는다.
import { useEffect, useRef, useState } from 'react';
import { G, Ico } from '../../components/Ico';
import { focusFirstItem, onMenuKeyDown } from '../../lib/menuKeys';
import { openWebLink } from '../../lib/richText';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { useDrop } from '../../lib/useDrop';
import { usePresence } from '../../lib/usePresence';

const EXTERNAL = '';
const GLOBE = '';
const LINK = '';

export default function PackMenu({ page, links, word, canInstall, onInstall }: { page: string; links: { name: string; url: string }[]; word: string; canInstall: boolean; onInstall: () => void }) {
  const d = useDrop();
  const menu = useRef<HTMLDivElement>(null);
  const sub = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const [subOpen, setSubOpen] = useState(false);
  const subPresence = usePresence(subOpen, sub); // 닫을 때도 애니메이션이 끝난 뒤 지운다
  useEffect(() => {
    if (d.open) focusFirstItem(menu.current);
    else setSubOpen(false);
  }, [d.open]);

  const openSub = (focus: boolean) => {
    setSubOpen(true);
    if (focus) requestAnimationFrame(() => focusFirstItem(sub.current));
  };
  const closeSub = () => {
    setSubOpen(false);
    trigger.current?.focus();
  };
  const go = (fn: () => void) => () => {
    d.close();
    fn();
  };
  const copy = () => invoke('clipboard_copy', { text: page }).then(() => showToast('모드팩 링크를 복사했어요'), () => showToast('복사하지 못했어요', true));
  const all = [{ name: '프로젝트 페이지', url: page }, ...links];

  return (
    <span className="pd-menu" ref={d.wrap}>
      <button type="button" className="pd-out" title="더 보기" aria-label="더 보기" aria-haspopup="menu" aria-expanded={d.open} onClick={d.toggle}>
        <Ico g={G.more} />
      </button>
      {!d.hidden && (
        <div className={`drop drop-menu pd-drop m-drop${d.closing ? ' closing' : ''}`} role="menu" ref={(el) => { menu.current = el; d.panel.current = el; }} onKeyDown={onMenuKeyDown}>
          <button type="button" role="menuitem" disabled={!canInstall} onMouseEnter={() => setSubOpen(false)} onClick={go(onInstall)}>
            <Ico g={G.down} />
            {word}
          </button>
          <div className="pd-sub-wrap" onMouseEnter={() => openSub(false)} onMouseLeave={() => setSubOpen(false)}>
            <button
              type="button"
              role="menuitem"
              ref={trigger}
              aria-haspopup="menu"
              aria-expanded={subOpen}
              onClick={() => openSub(true)}
              onKeyDown={(e) => {
                if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
                  e.preventDefault();
                  e.stopPropagation();
                  openSub(true);
                }
              }}
            >
              <Ico g={GLOBE} />
              링크
              <span className="pd-end">
                <Ico g={G.chevLeft} />
              </span>
            </button>
            {!subPresence.hidden && (
              <div
                className={`drop drop-menu pd-sub${subPresence.closing ? ' closing' : ''}`}
                role="menu"
                ref={sub}
                onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
                    e.preventDefault();
                    return closeSub();
                  }
                  onMenuKeyDown(e);
                }}
              >
                {all.map((l) => (
                  <button key={l.url} type="button" role="menuitem" onClick={go(() => void openWebLink(l.url))}>
                    {l.name}
                    <span className="pd-end">
                      <Ico g={EXTERNAL} />
                    </span>
                  </button>
                ))}
              </div>
            )}
          </div>
          <button type="button" role="menuitem" onMouseEnter={() => setSubOpen(false)} onClick={go(copy)}>
            <Ico g={LINK} />
            모드팩 링크 복사
          </button>
        </div>
      )}
    </span>
  );
}
