// 파일을 창 위로 끌어다 놓는 것을 받는다 (enabled인 동안만). 끄는 중이면 dragging이 true, 놓으면 경로 목록으로 onDrop을 부른다.
import { useEffect, useState } from 'react';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { inTauri } from '../../lib/tauri';

export function useFileDrop(enabled: boolean, onDrop: (paths: string[]) => void) {
  const [dragging, setDragging] = useState(false);
  useEffect(() => {
    if (!inTauri || !enabled) return;
    const off = getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === 'over' || p.type === 'enter') return setDragging(true);
      setDragging(false);
      if (p.type === 'drop' && p.paths.length) onDrop(p.paths);
    });
    return () => {
      off.then((f) => f());
      setDragging(false);
    };
  }, [enabled, onDrop]);
  return dragging;
}
