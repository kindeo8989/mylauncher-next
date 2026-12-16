// 시작 화면 꾸미기의 순수 계산. 아무것도 import하지 않는다 (시험: tests/launchLook.test.mts).

// 시작 화면에 깔 그림은 우리 홈 배경 통로(http://mlbg.localhost/...)의 주소만 받는다. 그 밖의 값은 버린다
export function cleanSplashImage(v: unknown): string | null {
  return typeof v === 'string' && v.length < 500 && /^http:\/\/mlbg\.localhost\/[^\s"'<>]+$/.test(v) ? v : null;
}
