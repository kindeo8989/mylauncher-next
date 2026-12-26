// 홈의 연결 상태 알약과, 연결 진단 목록(설정 > 정보도 같이 쓴다).
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { focusFirstItem, onMenuKeyDown } from '../lib/menuKeys';
import { type NetResult, getNet, runNetCheck, subscribeNet } from '../lib/statusStores';
import { usePresence } from '../lib/usePresence';

// ---- 연결 진단 목록 (항목 한 줄씩). 홈 알약의 메뉴와 설정 > 정보의 연결 상태 카드가 같이 쓴다 ----
export function NetList({ result }: { result: NetResult | null }) {
  if (!result) return <p className="versions">아직 확인하지 못했어요.</p>;
  return (
    <>
      {result.items.map((item, index) => (
        // --stagger-index: 메뉴가 열릴 때 위에서부터 하나씩 내려오는 순서 (motion.css)
        <div className="net-item" key={item.label} style={{ '--stagger-index': String(index) } as React.CSSProperties}>
          <span className={`dot ${item.ok ? 'online' : 'offline'}`}></span>
          <span className="net-text">
            <span>{item.label}</span>
            {!item.ok && <span className="net-reason">{item.reason}</span>}
          </span>
          {item.ok && <span className="net-ms">{`${item.ms}ms`}</span>}
        </div>
      ))}
      {result.internetDown && <p className="net-reason net-note">모든 곳에 닿지 않아요. 인터넷 연결이나 방화벽을 먼저 확인해 보세요.</p>}
    </>
  );
}

const NET_TITLES: Record<string, string> = { ok: '연결 정상', warn: '일부 연결 문제', bad: '인터넷 연결 안 됨' };

// ---- 연결 상태 알약: 문제가 있거나 확인을 못 했을 때만 보인다. 누르면 아래로 목록이 펼쳐진다 ----
// (확인 중·정상이면 숨김. 자세한 결과는 설정 > 정보와 로그 화면에 있다)
export function NetPill() {
  const { result, checking } = useSyncExternalStore(subscribeNet, getNet);
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  const quiet = checking || (result !== null && result.overall === 'ok');
  const isOpen = open && !quiet;
  // 확인을 다시 하는 동안 알약이 사라지면 메뉴도 닫아 둔다 (결과가 오면 알약만 다시 나타나고, 메뉴는 다시 눌러야 열린다)
  useEffect(() => {
    if (quiet) setOpen(false);
  }, [quiet]);
  const { hidden, closing } = usePresence(isOpen, menu); // 닫을 때도 부드럽게 접히도록, 애니메이션이 끝난 뒤에 숨긴다 (알약도 메뉴가 접힌 뒤에 숨는다)

  // 바깥을 누르거나 Esc를 누르면 닫는다
  useEffect(() => {
    if (!isOpen) return;
    focusFirstItem(menu.current);
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      setOpen(false);
      trigger.current?.focus(); // 닫으면 연 버튼으로 돌아간다
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [isOpen]);

  // 알약의 점 색: 모두 정상 = 초록, 일부만 문제 = 노랑, 모두 안 됨(인터넷 문제) = 빨강, 확인 중 = 회색
  const overall = !checking && result ? result.overall : '';
  const title = checking ? '연결 확인 중…' : result ? NET_TITLES[result.overall] : '연결 확인 못 함';

  return (
    <div className="net-wrap" id="net-wrap" ref={wrap} hidden={quiet && hidden}>
      <button ref={trigger} className="server-pill net-pill" id="net-pill" type="button" aria-haspopup="menu" aria-expanded={isOpen} aria-live="polite" onClick={() => setOpen(!isOpen)}>
        <span className={`dot${overall === 'ok' ? ' online' : ''}${overall === 'warn' ? ' warn' : ''}${overall === 'bad' ? ' offline' : ''}`} id="net-dot" aria-hidden="true"></span>
        <strong key={title} id="net-title" className="m-swap">{title}</strong>
        <span className="icon chev" aria-hidden="true">{""}</span>
      </button>
      <div ref={menu} className={`pop-menu net-menu${closing ? ' closing' : ''}`} id="net-menu" role="menu" hidden={hidden} onKeyDown={onMenuKeyDown}>
        <div id="net-list">
          <NetList result={result} />
        </div>
        <button type="button" id="net-recheck" disabled={checking} onClick={() => runNetCheck()}>다시 확인</button>
      </div>
    </div>
  );
}
