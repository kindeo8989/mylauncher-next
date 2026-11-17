// 스킨 그림을 다루는 도우미 (로그인한 계정의 얼굴·캐릭터, 서버 접속자 얼굴이 같이 쓴다)

// 옛 형식(64x32) 스킨은 모자 층에 투명한 부분이 하나도 없으면 검은 바탕이 칠해진 것이라서, 마인크래프트 본편처럼 모자 층을 쓰지 않는다.
// (그냥 겹쳐 그리면 얼굴이 통째로 까맣게 가려진다.) 새 형식(64x64)은 항상 쓴다.
export function overlayUsable(img: HTMLImageElement) {
  if (img.height !== 32) return true;
  const probe = document.createElement('canvas');
  probe.width = 64;
  probe.height = 32;
  const ctx = probe.getContext('2d', { willReadFrequently: true })!;
  ctx.drawImage(img, 0, 0);
  const { data } = ctx.getImageData(32, 0, 32, 32);
  for (let i = 3; i < data.length; i += 4) if (data[i] < 128) return true;
  return false;
}

// 스킨 정면 그림(16x32 도트)을 그린다. 아래층(얼굴·몸·팔·다리)을 먼저, 위층(모자·옷)을 그 위에 겹친다.
// 옛 형식(64x32)은 왼팔·왼다리가 따로 없어서 오른쪽을 뒤집어 쓰고, 위층 옷도 없다. slim은 팔이 3칸인 가는 팔이다.
export function drawSkin(canvas: HTMLCanvasElement, img: HTMLImageElement, slim: boolean) {
  const ctx = canvas.getContext('2d')!;
  ctx.imageSmoothingEnabled = false;
  ctx.clearRect(0, 0, 16, 32);
  const legacy = img.height === 32;
  const arm = slim ? 3 : 4;
  const part = (sx: number, sy: number, sw: number, sh: number, dx: number, dy: number, flip = false) => {
    ctx.save();
    if (flip) {
      ctx.translate(dx + sw, dy);
      ctx.scale(-1, 1);
      ctx.drawImage(img, sx, sy, sw, sh, 0, 0, sw, sh);
    } else {
      ctx.drawImage(img, sx, sy, sw, sh, dx, dy, sw, sh);
    }
    ctx.restore();
  };
  const rightArmX = slim ? 1 : 0;
  part(8, 8, 8, 8, 4, 0); // 얼굴
  part(20, 20, 8, 12, 4, 8); // 몸
  part(44, 20, arm, 12, rightArmX, 8); // 오른팔 (그림에서는 왼쪽)
  part(4, 20, 4, 12, 4, 20); // 오른다리
  if (legacy) {
    part(44, 20, arm, 12, 12, 8, true);
    part(4, 20, 4, 12, 8, 20, true);
  } else {
    part(36, 52, arm, 12, 12, 8); // 왼팔
    part(20, 52, 4, 12, 8, 20); // 왼다리
  }
  if (overlayUsable(img)) part(40, 8, 8, 8, 4, 0); // 모자(얼굴 위층)
  if (!legacy) {
    part(20, 36, 8, 12, 4, 8); // 윗옷
    part(44, 36, arm, 12, rightArmX, 8); // 오른쪽 소매
    part(52, 52, arm, 12, 12, 8); // 왼쪽 소매
    part(4, 36, 4, 12, 4, 20); // 오른쪽 바지
    part(4, 52, 4, 12, 8, 20); // 왼쪽 바지
  }
}

// 8x8 얼굴: 얼굴 위에 모자(투명 부분은 그대로 비친다)를 겹쳐 그린다.
export function drawFace(canvas: HTMLCanvasElement, img: HTMLImageElement) {
  const ctx = canvas.getContext('2d')!;
  ctx.imageSmoothingEnabled = false;
  ctx.clearRect(0, 0, 8, 8);
  ctx.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8);
  if (overlayUsable(img)) ctx.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8);
}
