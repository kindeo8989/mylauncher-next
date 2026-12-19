// 위쪽 줄의 ⋯ 더 보기: 새로고침 · 로그 보기 · 문제 보고. (업데이트는 ↓ 창에 있다)
import { useEffect, useRef } from 'react';
import { makeProblemReport, reportSaved } from '../lib/problemReport';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';
import { openLogs } from '../lib/play/playFlow';
import { showToast } from '../lib/toast';
import { useDrop } from '../lib/useDrop';
import { G, Ico } from './Ico';

export default function MoreMenu({ onRefresh }: { onRefresh: () => void }) {
  const d = useDrop();
  const menu = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (d.open) focusFirstItem(menu.current);
  }, [d.open]);

  const report = async () => {
    d.close();
    const text = await makeProblemReport();
    showToast(text, !reportSaved(text));
  };
  const go = (fn: () => void) => () => {
    d.close();
    fn();
  };

  return (
    <span className="top-wrap" ref={d.wrap}>
      <button type="button" className="top-sq" title="런처 메뉴" aria-label="런처 메뉴" aria-haspopup="menu" aria-expanded={d.open} onClick={d.toggle}>
        <Ico g={G.more} />
      </button>
      {!d.hidden && (
        <div className={`drop drop-menu m-drop${d.closing ? ' closing' : ''}`} role="menu" ref={(el) => { menu.current = el; d.panel.current = el; }} onKeyDown={onMenuKeyDown}>
          <button type="button" role="menuitem" onClick={go(onRefresh)}>
            <Ico g={G.refresh} />이 화면 새로고침
            <kbd>F5</kbd>
          </button>
          <button type="button" role="menuitem" onClick={go(() => openLogs())}>
            <Ico g={G.log} />
            로그 보기
          </button>
          <button type="button" role="menuitem" onClick={report}>
            <Ico g={G.report} />
            문제 보고 파일 만들기
          </button>
        </div>
      )}
    </span>
  );
}
