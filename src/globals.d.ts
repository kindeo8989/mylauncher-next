// 전역(window)에서 쓰는 것들의 타입.
// 지금 쓰는 포인트 색 정보: requested = 고른 색, used = 읽기 보장으로 고친 색, fixed = 고쳤는지 (public/theme.js)
// 테마 공유 코드에 담기는 값 (모두 선택). dim은 설정 파일 값(homeBgDim)이라 화면이 따로 저장한다
interface ThemeCodeValue {
  theme?: string;
  palette?: string;
  custom?: string;
  dim?: number;
  look?: Record<string, string>;
  season?: { deco?: boolean; particles?: boolean; level?: number; accent?: boolean; holiday?: boolean }; // 계절 효과 (코드 v2)
}
interface LookChoice {
  get(): string;
  set(value: string): void;
}
interface LookInfo {
  requested: string | null;
  used: string | null;
  fixed: boolean;
  palette: string;
}
// 겹쳐 쓰는 모양 한 층 (인스턴스·시간대). 비어 있는 칸은 아래 층을 따른다
interface LookLayer {
  theme?: string;
  palette?: string;
  custom?: string;
}
interface Window {
  launcher: typeof import('./bridge/launcher').launcher;
  // public/theme.js가 만든다
  launcherTheme: { get(): string; set(value: string): void; [key: string]: unknown };
  launcherPalette: {
    get(): string;
    set(value: string): void;
    getCustom(): string | null;
    setCustom(hex: string, remember?: boolean): void;
    getRecent(): string[];
    getInfo(): LookInfo;
    setBgAccent(hex: string | null): void;
    setSkinAccent(hex: string | null): void;
    subscribe(fn: () => void): () => void;
  };
  // 홈 모양·배치 한 칸 (public/theme.js의 LOOK_CHOICES). 이름·값은 거기와 같다
  launcherHomeNews: LookChoice; // right | left | off
  launcherHomePills: LookChoice; // show | off
  launcherHomeShelf: LookChoice; // show | off
  launcherHomePlay: LookChoice; // right | left
  launcherHomeManage: LookChoice; // show | off
  launcherRadius: LookChoice; // sharp | normal | round
  launcherGlass: LookChoice; // weak | normal | strong
  launcherLookChoices: {
    getAll(): Record<string, string>;
    setAll(values: Record<string, string>): void;
    resetLayout(): void;
    isLayoutDefault(): boolean;
  };
  // 테마 공유 코드 (public/theme.js의 encodeThemeCode·decodeThemeCode)
  launcherThemeCode: {
    encode(value: ThemeCodeValue): string;
    decode(text: string): { ok: true; value: ThemeCodeValue } | { ok: false; error: string };
    current(): ThemeCodeValue;
    apply(value: ThemeCodeValue): void;
  };
  // 인스턴스·시간대가 "지금만" 덮어쓰는 모양 (저장 안 함)
  launcherLook: {
    setLayer(name: 'time' | 'season' | 'instance', value: LookLayer | null): void;
    getEffective(): LookLayer;
  };
  // 보기 편하게: 화면 확대(90·100·110·125)·색약 모드·고대비 모드 (public/theme.js)
  launcherAccess: { get(): { zoom: number; cvd: boolean; hc: boolean }; set(next: { zoom?: number; cvd?: boolean; hc?: boolean }): void; applyZoom(): void };
  launcherMotion: { getReduced(): boolean; setReduced(value: boolean): void; [key: string]: unknown };
}
