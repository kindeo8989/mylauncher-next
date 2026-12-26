// 선택 목록. 기본 <select>는 펼침·닫힘 애니메이션과 모양을 바꿀 수 없어서 직접 그린다 (.dd, styles/css/settings-parts.css).
// 설정·백업 복원 창의 목록도 이 부품을 쓴다 (field={false}, fit, liveKeys).
import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { usePresence } from '../lib/usePresence';

interface DropdownOption {
  value: string;
  label: string;
  /** 항목 오른쪽 끝(체크 표시 앞)에 붙는 작은 그림 (받을 곳 로고 등) */
  icon?: ReactNode;
}

interface Props {
  value: string;
  options: DropdownOption[];
  onChange: (value: string) => void;
  disabled?: boolean;
  /** 이 칸의 이름이 적힌 요소의 id (aria-labelledby) */
  labelledBy?: string;
  ariaLabel?: string;
  className?: string;
  /** 입력 칸과 같은 높이·폭(36px, 가득)의 모양(.dd-field). 설정의 작은 목록은 false */
  field?: boolean;
  /** 목록 폭을 글자에 맞추고(긴 글자가 줄바꿈되지 않게), 버튼이 화면 오른쪽 절반이면 오른쪽 끝을 맞춘다 (설정·창 안의 목록) */
  fit?: boolean;
  /** ↑↓를 누르면 Enter 없이 바로 고른다 (테마처럼 바로 적용되는 목록) */
  liveKeys?: boolean;
  /** 항목이 많은 목록: 스크롤 없이 보이도록 높이 제한을 넉넉하게 (남은 자리까지만) */
  tall?: boolean;
  /** 여럿을 고르는 목록 (제작자 페이지의 종류 거르기): 고른 것에 체크가 붙고, 눌러도 닫히지 않는다. 버튼에는 value 대신 label이 보인다 */
  multi?: { values: string[]; onToggle: (value: string) => void; label: string };
}

export function Dropdown({ value, options, onChange, disabled, labelledBy, ariaLabel, className, field = true, fit = false, liveKeys = false, tall = false, multi }: Props) {
  const [open, setOpen] = useState(false);
  const [up, setUp] = useState(false);
  const [pos, setPos] = useState<{ left?: number; right?: number; width?: number; minWidth?: number; maxWidth?: number; top?: number; bottom?: number; maxHeight: number } | null>(null);
  const [active, setActive] = useState(0); // 키보드로 짚은 항목 (고르기 전)
  const wrap = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const id = useId();
  const { hidden, closing } = usePresence(open, list);

  const selected = options.findIndex((o) => o.value === value);
  const label = multi ? multi.label : (options[selected]?.label ?? '');

  const openList = () => {
    if (disabled) return;
    // 목록은 popover(맨 위 층)로 띄워서, 창(dialog)의 안쪽 칸에 잘리거나 창의 움직임(transform)·흐림에 위치가 끌려가지 않게 한다.
    // 맨 위 층의 위치는 늘 화면 기준이라 버튼 좌표를 그대로 쓴다. 화면 아래에 자리가 모자라면 위로 펼치고, 높이는 남은 자리에 맞춘다.
    const rect = button.current!.getBoundingClientRect();
    const below = window.innerHeight - rect.bottom - 18;
    const above = rect.top - 18;
    const flip = below < 160 && above > below;
    setUp(flip);
    const vertical = {
      top: flip ? undefined : rect.bottom + 6,
      bottom: flip ? window.innerHeight - rect.top + 6 : undefined,
      maxHeight: Math.max(120, Math.min(tall ? 440 : 240, flip ? above : below)),
    };
    if (fit) {
      const alignRight = rect.left + rect.width / 2 > window.innerWidth / 2;
      setPos({
        ...vertical,
        left: alignRight ? undefined : rect.left,
        right: alignRight ? window.innerWidth - rect.right : undefined,
        minWidth: rect.width,
        maxWidth: Math.min(420, window.innerWidth - 24),
      });
    } else setPos({ ...vertical, left: rect.left, width: rect.width });
    setActive(Math.max(0, selected));
    setOpen(true);
  };

  // hidden이 풀리고 걸릴 때 맨 위 층에도 올리고 내린다 (위치는 위에서 정한 값, 그린 직후 바로 올라온다)
  useLayoutEffect(() => {
    const el = list.current;
    if (!el) return;
    const shown = el.matches(':popover-open');
    if (!hidden && !shown) el.showPopover();
    else if (hidden && shown) el.hidePopover();
  }, [hidden]);

  // 열린 동안: 바깥을 누르거나, 창이 가려지거나, 뒤의 칸이 스크롤되면 닫는다 (fixed라서 버튼과 어긋나기 때문)
  useEffect(() => {
    if (!open) return;
    list.current?.removeAttribute('data-quick');
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false);
    };
    const onScroll = (e: Event) => {
      if (list.current?.contains(e.target as Node)) return;
      list.current?.setAttribute('data-quick', ''); // 뒤의 칸만 움직여 목록이 떠 보이므로 짧게 사라진다 (motion.css)
      setOpen(false);
    };
    const onBlur = () => setOpen(false);
    document.addEventListener('mousedown', onDown);
    document.addEventListener('scroll', onScroll, true);
    window.addEventListener('resize', onBlur);
    window.addEventListener('blur', onBlur);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('scroll', onScroll, true);
      window.removeEventListener('resize', onBlur);
      window.removeEventListener('blur', onBlur);
    };
  }, [open]);

  // 짚은 항목이 목록 안에서 보이게 굴린다 (열 때는 고른 항목으로)
  useEffect(() => {
    if (!open) return;
    // scrollIntoView는 뒤의 창까지 굴려서 "뒤의 칸이 스크롤되면 닫는" 규칙에 걸리므로, 목록만 직접 굴린다
    const box = list.current;
    const item = box?.children[active] as HTMLElement | undefined;
    if (!box || !item) return;
    if (item.offsetTop < box.scrollTop) box.scrollTop = item.offsetTop - 8;
    else if (item.offsetTop + item.offsetHeight > box.scrollTop + box.clientHeight) box.scrollTop = item.offsetTop + item.offsetHeight - box.clientHeight + 8;
  }, [open, active]);

  // 쓸 수 없는 상태가 되면(버전 목록을 새로 받는 중 등) 열려 있던 목록을 닫는다
  useEffect(() => {
    if (disabled) setOpen(false);
  }, [disabled]);

  const choose = (index: number) => {
    const option = options[index];
    if (multi) {
      if (option) multi.onToggle(option.value);
      return; // 여럿 고르기는 열어 둔다
    }
    if (option && option.value !== value) onChange(option.value);
    setOpen(false);
    button.current?.focus();
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && open) {
      // 이 목록만 닫는다 (창(dialog)까지 닫히지 않게 막는다)
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!open) return openList();
      const next = Math.max(0, Math.min(options.length - 1, active + (e.key === 'ArrowDown' ? 1 : -1)));
      setActive(next);
      if (liveKeys && options[next] && options[next].value !== value) onChange(options[next].value); // 목록은 열어 둔다 (연달아 고를 수 있게)
    } else if (e.key === 'Home' || e.key === 'End') {
      if (!open) return;
      e.preventDefault();
      setActive(e.key === 'Home' ? 0 : options.length - 1);
    } else if ((e.key === 'Enter' || e.key === ' ') && open) {
      e.preventDefault();
      choose(active);
    } else if (e.key === 'Tab') {
      setOpen(false);
    }
  };

  return (
    <div ref={wrap} className={`dd${field ? ' dd-field' : ''}${up ? ' dd-up' : ''}${className ? ` ${className}` : ''}`}>
      <button
        ref={button}
        type="button"
        className="dd-button"
        disabled={disabled}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-labelledby={labelledBy}
        aria-label={labelledBy ? undefined : ariaLabel}
        aria-activedescendant={open ? `${id}-${active}` : undefined}
        onClick={() => (open ? setOpen(false) : openList())}
        onKeyDown={onKeyDown}
      >
        <span>{label}</span>
      </button>
      <ul
        ref={list}
        popover="manual"
        aria-multiselectable={multi ? true : undefined}
        className={`dd-list dd-scroll${closing ? ' closing' : ''}`}
        role="listbox"
        hidden={hidden}
        style={
          pos
            ? {
                position: 'fixed',
                left: pos.left ?? 'auto',
                right: pos.right ?? 'auto',
                width: pos.width ?? 'max-content',
                minWidth: pos.minWidth,
                maxWidth: pos.maxWidth,
                top: pos.top ?? 'auto',
                bottom: pos.bottom ?? 'auto',
                maxHeight: pos.maxHeight,
              }
            : undefined
        }
      >
        {options.map((o, i) => (
          <li
            key={o.value}
            id={`${id}-${i}`}
            className={i === active && open ? 'dd-item kb' : 'dd-item'}
            role="option"
            aria-selected={multi ? multi.values.includes(o.value) : i === selected}
            onClick={() => choose(i)}
          >
            {o.icon ? (
              <>
                <span className="dd-label">{o.label}</span>
                {o.icon}
              </>
            ) : (
              o.label
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}
