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
