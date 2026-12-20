// 플레이를 누른 뒤 모드 검사·안내 창을 거치는 사이 다른 인스턴스를 골랐는지 본다. (import 없이 유지, 시험이 본다)
// pressed: 플레이를 누른 순간의 인스턴스 id(모르면 빈 글자), current: 지금 고른 인스턴스 id
export function launchTargetChanged(pressed: string, current: string): boolean {
  return pressed !== '' && pressed !== current;
}
