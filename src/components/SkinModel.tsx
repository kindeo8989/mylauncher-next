// 스킨을 CSS 3D로 입체로 보여 준다 (새 프로그램 없이). 상자 6면마다 스킨 그림의 해당 칸을 배경으로 붙인다.
// 마인크래프트 상자 펼친 모양: 위·아래 줄 [위][아래], 가운데 줄 [오른쪽][앞][왼쪽][뒤] (u, v는 상자의 왼쪽 위 칸)
// 옛 형식(64×32)은 왼팔·왼다리가 없어 오른쪽을 거울로 쓰고, 겉옷 층은 모자만 (overlayUsable일 때).
import { useEffect, useRef, useState, type CSSProperties } from 'react';
import { overlayUsable } from '../lib/skin';

const S = 8; // 스킨 1칸 = 8px (캐릭터 키 32칸 = 256px)

type Box = { u: number; v: number; w: number; h: number; d: number; x: number; y: number; grow?: number; mirror?: boolean };

// x, y: 캐릭터 가운데 위를 0으로 한 상자 가운데 (칸). 그릴 때는 키의 가운데(y 16)를 돌리는 중심으로 옮긴다
function parts(slim: boolean, legacy: boolean, hat: boolean): Box[] {
  const a = slim ? 3 : 4;
  const ax = 4 + a / 2;
  const base: Box[] = [
    { u: 0, v: 0, w: 8, h: 8, d: 8, x: 0, y: 4 }, // 머리
    { u: 16, v: 16, w: 8, h: 12, d: 4, x: 0, y: 14 }, // 몸
    { u: 40, v: 16, w: a, h: 12, d: 4, x: -ax, y: 14 }, // 오른팔 (보는 쪽 왼쪽)
    { u: 0, v: 16, w: 4, h: 12, d: 4, x: -2, y: 26 }, // 오른다리
    legacy ? { u: 40, v: 16, w: a, h: 12, d: 4, x: ax, y: 14, mirror: true } : { u: 32, v: 48, w: a, h: 12, d: 4, x: ax, y: 14 }, // 왼팔
    legacy ? { u: 0, v: 16, w: 4, h: 12, d: 4, x: 2, y: 26, mirror: true } : { u: 16, v: 48, w: 4, h: 12, d: 4, x: 2, y: 26 }, // 왼다리
  ];
  const over: Box[] = hat ? [{ u: 32, v: 0, w: 8, h: 8, d: 8, x: 0, y: 4, grow: 1 }] : [];
  if (!legacy)
    over.push(
      { u: 16, v: 32, w: 8, h: 12, d: 4, x: 0, y: 14, grow: 0.5 }, // 윗옷
      { u: 40, v: 32, w: a, h: 12, d: 4, x: -ax, y: 14, grow: 0.5 }, // 오른쪽 소매
      { u: 48, v: 48, w: a, h: 12, d: 4, x: ax, y: 14, grow: 0.5 }, // 왼쪽 소매
      { u: 0, v: 32, w: 4, h: 12, d: 4, x: -2, y: 26, grow: 0.5 }, // 오른쪽 바지
      { u: 0, v: 48, w: 4, h: 12, d: 4, x: 2, y: 26, grow: 0.5 }, // 왼쪽 바지
    );
  return [...base, ...over];
}

function BoxEl({ b, url, texH }: { b: Box; url: string; texH: number }) {
  const { u, v, w, h, d, grow = 0 } = b;
  const face = (key: string, fu: number, fv: number, fw: number, fh: number, t: string, shade: string) => {
    const style: CSSProperties = {
      width: fw * S,
      height: fh * S,
      left: ((w - fw) * S) / 2,
      top: ((h - fh) * S) / 2,
      backgroundImage: `url("${url}")`,
      backgroundSize: `${64 * S}px ${texH * S}px`,
      backgroundPosition: `${-fu * S}px ${-fv * S}px`,
      transform: t,
    };
    return <i key={key} className={`sk-f ${shade}`} style={style} />;
  };
  const sx = ((w + grow) / w) * (b.mirror ? -1 : 1);
  const box: CSSProperties = {
    width: w * S,
    height: h * S,
    transform: `translate3d(${b.x * S - (w * S) / 2}px, ${(b.y - 16) * S - (h * S) / 2}px, 0) scale3d(${sx}, ${(h + grow) / h}, ${(d + grow) / d})`,
  };
  return (
    <div className="sk-box" style={box}>
      {face('front', u + d, v + d, w, h, `translateZ(${(d * S) / 2}px)`, 'lit')}
      {face('back', u + 2 * d + w, v + d, w, h, `rotateY(180deg) translateZ(${(d * S) / 2}px)`, 'side')}
      {face('right', u, v + d, d, h, `rotateY(-90deg) translateZ(${(w * S) / 2}px)`, 'side')}
      {face('left', u + d + w, v + d, d, h, `rotateY(90deg) translateZ(${(w * S) / 2}px)`, 'side')}
      {face('top', u + d, v, w, d, `rotateX(90deg) translateZ(${(h * S) / 2}px)`, 'top')}
      {face('bottom', u + d + w, v, w, d, `rotateX(-90deg) translateZ(${(h * S) / 2}px)`, 'low')}
    </div>
  );
}

// yaw: 좌우로 돈 각도. 끌거나 ←→ 키로 돌리고, 휠로 크게·작게
export default function SkinModel({ url, slim, yaw, onYaw }: { url: string; slim: boolean; yaw: number; onYaw: (y: number) => void }) {
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  const [pitch, setPitch] = useState(-8);
  const [zoom, setZoom] = useState(0.85);
  const drag = useRef<{ x: number; y: number; yaw: number; pitch: number } | null>(null);

  useEffect(() => {
    let live = true;
    const i = new Image();
    i.onload = () => live && setImg(i);
    i.onerror = () => live && setImg(null);
    i.src = url;
    return () => {
      live = false;
    };
  }, [url]);

  // 새 그림이 읽힐 때까지 옛 그림을 옛 팔 모양 그대로 둔다 (한순간 비지 않게)
  const fresh = img?.src === url;
  const shownSlim = useRef(slim);
  useEffect(() => {
    if (fresh) shownSlim.current = slim;
  }, [fresh, slim]);

  if (!img) return <div className="sk-stage" />;
  const legacy = img.height === 32;
  const list = parts(fresh ? slim : shownSlim.current, legacy, overlayUsable(img));

  return (
    <div
      className="sk-stage"
      tabIndex={0}
      role="img"
      aria-label="스킨 입체 미리 보기. 끌거나 화살표 키로 돌리고, 휠로 크게 볼 수 있어요"
      onPointerDown={(e) => {
        drag.current = { x: e.clientX, y: e.clientY, yaw, pitch };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        const g = drag.current;
        if (!g) return;
        onYaw(g.yaw + (e.clientX - g.x) * 0.6);
        setPitch(Math.max(-30, Math.min(30, g.pitch - (e.clientY - g.y) * 0.3)));
      }}
      onPointerUp={() => (drag.current = null)}
      onPointerCancel={() => (drag.current = null)}
      onWheel={(e) => setZoom((z) => Math.max(0.6, Math.min(1.6, z - Math.sign(e.deltaY) * 0.1)))}
      onKeyDown={(e) => {
        if (e.key === 'ArrowLeft') onYaw(yaw - 15);
        else if (e.key === 'ArrowRight') onYaw(yaw + 15);
        else return;
        e.preventDefault();
      }}
    >
      <div className="sk-model" style={{ transform: `scale(${zoom}) rotateX(${pitch}deg) rotateY(${yaw}deg)` }}>
        {list.map((b, i) => (
          <BoxEl key={i} b={b} url={img.src} texH={img.height} />
        ))}
      </div>
    </div>
  );
}
