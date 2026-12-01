// 스킨 얼굴(8x8). 스킨이 없으면 사람 모양 아이콘을 보여 준다. 왼쪽 줄 계정 칸·내 인스턴스·설정 계정 카드·처음 설정 화면이 같은 그림을 쓴다.
import { useSyncExternalStore } from 'react';
import { getAccount, subscribeAccount } from '../lib/accountStore';
import { drawFace } from '../lib/skin';

export function FaceBox({ canvasId, iconId }: { canvasId: string; iconId: string }) {
  const { skin } = useSyncExternalStore(subscribeAccount, getAccount);
  const draw = (canvas: HTMLCanvasElement | null) => {
    if (canvas && skin) drawFace(canvas, skin.img);
  };
  return (
    <>
      <canvas id={canvasId} width="8" height="8" aria-hidden="true" hidden={!skin} ref={draw}></canvas>
      <span className="icon" id={iconId} aria-hidden="true" hidden={Boolean(skin)}>
        {''}
      </span>
    </>
  );
}
