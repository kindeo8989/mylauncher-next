// 인스턴스 아이콘 그리기: 16x16 그림판. 연필·지우개·채우기·스포이트, 기본 16색 + 직접 고르기, 되돌리기(Ctrl+Z).
// 저장은 128x128 PNG(이웃 칸 색 그대로 8배)를 instance_set_icon으로. 지금 아이콘을 불러와 고칠 수도 있다(16x16으로 줄여서).
// 계산은 lib/instances/iconPaint.ts (시험 있음). 키보드: 화살표로 칸 옮기기, Space/Enter로 칠하기.
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { reloadInstances } from '../../../lib/instances/instancesStore';
import { GRID, OUT, PALETTE16, cleanColor, emptyGrid, fill, gridToRgba, isBlank, paint, paintLine, rgbaToGrid, type Cell, type Grid } from '../../../lib/instances/iconPaint';
import { invoke } from '../../../lib/tauri';
import { showToast } from '../../../lib/toast';
import { useDialog } from '../parts';

type Tool = 'pen' | 'eraser' | 'fill' | 'pick';
const TOOLS: { value: Tool; label: string; hint: string }[] = [
  { value: 'pen', label: '연필', hint: '고른 색으로 칠해요' },
  { value: 'eraser', label: '지우개', hint: '칸을 투명하게 해요' },
  { value: 'fill', label: '채우기', hint: '이어진 같은 색을 한 번에 칠해요' },
  { value: 'pick', label: '스포이트', hint: '칸의 색을 집어요' },
];
const CELL = 20; // 화면에서 한 칸의 크기(px)
const MAX_UNDO = 50;

// 지금 아이콘(data 주소·https)을 16x16 칸으로 읽는다. 다른 곳의 그림은 브라우저가 못 읽게 막을 수 있어(null) 그때는 빈 그림으로 시작한다
function loadGrid(src: string): Promise<Grid | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      try {
        const c = document.createElement('canvas');
        c.width = c.height = GRID;
        const ctx = c.getContext('2d', { willReadFrequently: true });
        if (!ctx) return resolve(null);
        ctx.drawImage(img, 0, 0, GRID, GRID);
        resolve(rgbaToGrid(ctx.getImageData(0, 0, GRID, GRID).data));
      } catch {
        resolve(null);
      }
    };
    img.onerror = () => resolve(null);
    img.src = src;
  });
}

// 칸 → 128x128 PNG data 주소
function toPng(grid: Grid): string {
  const c = document.createElement('canvas');
  c.width = c.height = OUT;
  const ctx = c.getContext('2d')!;
  const data = gridToRgba(grid);
  ctx.putImageData(new ImageData(data, OUT, OUT), 0, 0);
  return c.toDataURL('image/png');
}

export function IconPainterDialog({ open, inst, onClose }: { open: boolean; inst: { id: string; name: string; icon: string | null }; onClose: () => void }) {
  const ref = useDialog(open);
  const canvas = useRef<HTMLCanvasElement>(null);
  const preview = useRef<HTMLCanvasElement>(null);
  const [grid, setGrid] = useState<Grid>(emptyGrid);
  const [undo, setUndo] = useState<Grid[]>([]);
  const [tool, setTool] = useState<Tool>('pen');
  const [color, setColor] = useState(PALETTE16[5]);
  const [cursor, setCursor] = useState(0); // 키보드로 가리키는 칸
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);
  const last = useRef<number | null>(null); // 끌고 있는 동안 직전 칸 (null이면 안 끄는 중)

  // 열 때마다 지금 아이콘을 불러온다 (없으면 빈 그림)
  useEffect(() => {
    if (!open) return;
    let alive = true;
    setUndo([]);
    setNote('');
    setCursor(0);
    setGrid(emptyGrid());
    if (inst.icon) {
      void loadGrid(inst.icon).then((g) => {
        if (!alive) return;
        if (g) setGrid(g);
        else setNote('지금 아이콘은 불러올 수 없어서 빈 그림으로 시작해요.');
      });
    }
    return () => {
      alive = false;
    };
  }, [open, inst.id, inst.icon]);

  // 그림판과 작은 미리 보기를 그린다. 바탕 체크무늬 색은 화면 변수에서 읽는다 (투명 칸이 보이게)
  useEffect(() => {
    const c = canvas.current;
    if (!c || !open) return;
    const ctx = c.getContext('2d')!;
    const css = getComputedStyle(c);
    const a = css.getPropertyValue('--log-bg').trim() || '#000';
    const b = css.getPropertyValue('--card-bg-soft').trim() || '#222';
    const line = css.getPropertyValue('--border').trim() || '#444';
    const focus = css.getPropertyValue('--select-border').trim() || '#fff';
    for (let i = 0; i < GRID * GRID; i += 1) {
      const x = (i % GRID) * CELL;
      const y = Math.floor(i / GRID) * CELL;
      ctx.fillStyle = (i % GRID) + Math.floor(i / GRID) & 1 ? a : b;
      ctx.fillRect(x, y, CELL, CELL);
      const col = cleanColor(grid[i]);
      if (col) {
        ctx.fillStyle = col;
        ctx.fillRect(x, y, CELL, CELL);
      }
    }
    ctx.strokeStyle = line;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let k = 1; k < GRID; k += 1) {
      ctx.moveTo(k * CELL + 0.5, 0);
      ctx.lineTo(k * CELL + 0.5, GRID * CELL);
      ctx.moveTo(0, k * CELL + 0.5);
      ctx.lineTo(GRID * CELL, k * CELL + 0.5);
    }
    ctx.stroke();
    ctx.strokeStyle = focus; // 가리키는 칸
    ctx.lineWidth = 2;
    ctx.strokeRect((cursor % GRID) * CELL + 1, Math.floor(cursor / GRID) * CELL + 1, CELL - 2, CELL - 2);
    const p = preview.current?.getContext('2d');
    if (p) {
      p.clearRect(0, 0, GRID, GRID);
      grid.forEach((cell, i) => {
        const col = cleanColor(cell);
        if (!col) return;
        p.fillStyle = col;
        p.fillRect(i % GRID, Math.floor(i / GRID), 1, 1);
      });
    }
  }, [grid, cursor, open]);

  const push = (g: Grid) => setUndo((u) => [...u.slice(-(MAX_UNDO - 1)), g]);
  const undoOnce = () =>
    setUndo((u) => {
      if (!u.length) return u;
      setGrid(u[u.length - 1]);
      return u.slice(0, -1);
    });

  // 칸 하나에 도구를 쓴다. 칠한 결과(바뀌었으면)를 돌려준다
  const apply = (g: Grid, i: number, from: number | null): Grid => {
    const paintColor: Cell = tool === 'eraser' ? null : color;
    if (tool === 'pen' || tool === 'eraser') return from === null ? paint(g, i, paintColor) : paintLine(g, from, i, paintColor);
    if (tool === 'fill') return fill(g, i, color);
    const picked = cleanColor(g[i]);
    if (picked) {
      setColor(picked);
      setTool('pen');
    }
    return g;
  };

  const cellAt = (e: PointerEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const x = Math.min(GRID - 1, Math.max(0, Math.floor(((e.clientX - r.left) / r.width) * GRID)));
    const y = Math.min(GRID - 1, Math.max(0, Math.floor(((e.clientY - r.top) / r.height) * GRID)));
    return y * GRID + x;
  };
  const down = (e: PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const i = cellAt(e);
    setCursor(i);
    const next = apply(grid, i, null);
    if (next !== grid) {
      push(grid);
      setGrid(next);
    }
    last.current = tool === 'pen' || tool === 'eraser' ? i : null;
  };
  const move = (e: PointerEvent<HTMLCanvasElement>) => {
    if (last.current === null) return;
    const i = cellAt(e);
    const from = last.current; // 갱신 함수는 나중에 돌아서, 지금 값을 먼저 담아 둔다
    if (i === from) return;
    setCursor(i);
    setGrid((g) => apply(g, i, from));
    last.current = i;
  };
  const up = () => {
    last.current = null;
  };

  const key = (e: KeyboardEvent<HTMLCanvasElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      return undoOnce();
    }
    const step = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, number[]>)[e.key];
    if (step) {
      e.preventDefault();
      const x = Math.min(GRID - 1, Math.max(0, (cursor % GRID) + step[0]));
      const y = Math.min(GRID - 1, Math.max(0, Math.floor(cursor / GRID) + step[1]));
      const i = y * GRID + x;
      setCursor(i);
      if (e.shiftKey && (tool === 'pen' || tool === 'eraser')) setGrid((g) => apply(g, i, cursor)); // Shift를 누른 채 옮기면 칠하며 간다
      return;
    }
    if (e.key === ' ' || e.key === 'Enter') {
      e.preventDefault();
      const next = apply(grid, cursor, null);
      if (next !== grid) {
        push(grid);
        setGrid(next);
      }
    }
  };

  const save = async () => {
    if (isBlank(grid)) return setNote('칠한 칸이 없어요. 그림을 그려 주세요.');
    setBusy(true);
    try {
      const r = await invoke<{ ok: boolean; error?: string }>('instance_set_icon', { id: inst.id, icon: toPng(grid) });
      if (!r.ok) return setNote(r.error ?? '저장하지 못했어요.');
      await reloadInstances();
      showToast('아이콘을 바꿨어요');
      onClose();
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog paint-dialog" aria-labelledby="paint-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="paint-title" className="paint-title">
          아이콘 그리기
        </h2>
        <div className="paint">
          <div className="paint-board">
            <canvas
              ref={canvas}
              className="paint-canvas"
              width={GRID * CELL}
              height={GRID * CELL}
              tabIndex={0}
              role="application"
              aria-label="아이콘 그림판. 화살표로 칸을 옮기고 스페이스로 칠해요. Shift와 화살표는 칠하면서 옮겨요. Ctrl+Z는 되돌리기예요"
              onPointerDown={down}
              onPointerMove={move}
              onPointerUp={up}
              onPointerCancel={up}
              onKeyDown={key}
            />
          </div>
          <div className="paint-side">
            <div className="paint-tools" role="group" aria-label="도구">
              {TOOLS.map((t) => (
                <button key={t.value} type="button" className="outline-button paint-tool" aria-pressed={tool === t.value} title={t.hint} onClick={() => setTool(t.value)}>
                  {t.label}
                </button>
              ))}
            </div>
            <div className="paint-colors" role="group" aria-label="색">
              {PALETTE16.map((c) => (
                <button
                  key={c}
                  type="button"
                  className="paint-swatch"
                  style={{ background: c }}
                  aria-label={`색 ${c.toUpperCase()}`}
                  aria-pressed={color === c && tool !== 'eraser'}
                  onClick={() => {
                    setColor(c);
                    if (tool === 'eraser' || tool === 'pick') setTool('pen');
                  }}
                />
              ))}
            </div>
            <label className="paint-custom">
              <span className="versions">직접 고르기</span>
              <input
                type="color"
                className="sp-color"
                aria-label="그림판 색 직접 고르기"
                value={color}
                onChange={(e) => {
                  setColor(e.target.value);
                  if (tool === 'eraser' || tool === 'pick') setTool('pen');
                }}
              />
            </label>
            <div className="paint-preview">
              <canvas ref={preview} width={GRID} height={GRID} aria-hidden="true" />
              <span className="versions">실제 크기</span>
            </div>
            <div className="paint-tools">
              <button type="button" className="secondary-button" disabled={!undo.length} onClick={undoOnce}>
                되돌리기
              </button>
              <button type="button" className="secondary-button" disabled={isBlank(grid)} onClick={() => (push(grid), setGrid(emptyGrid()))}>
                모두 지우기
              </button>
            </div>
          </div>
        </div>
        <div className="logout-foot">
          <p className="versions foot-note" role="status">
            {note || '칸을 눌러 칠하세요. 저장하면 128×128 그림이 돼요'}
          </p>
          <button className="secondary-button" type="button" onClick={onClose}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" disabled={busy} onClick={save}>
            저장
          </button>
        </div>
      </div>
    </dialog>
  );
}
