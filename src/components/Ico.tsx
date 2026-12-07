// 윈도우 아이콘 글꼴의 글자 하나 (장식이라 화면 읽기 프로그램은 건너뛴다)
export const Ico = ({ g }: { g: string }) => (
  <span className="icon" aria-hidden="true">
    {g}
  </span>
);

export const G = {
  search: '',
  down: '',
  more: '',
  gear: '',
  tune: '',
  user: '',
  play: '',
  mods: '',
  world: '',
  folder: '',
  refresh: '',
  log: '',
  report: '',
  check: '',
  plus: '',
  left: '',
  right: '',
  bell: '',
  note: '',
  copy: '',
  photo: '',
  file: '',
  chevUp: '\uE70E',
  chevLeft: '\uE76B',
  chevRight: '\uE76C',
  chevDown: '',
  filter: '',
} as const;

// 서버 모양 아이콘 (글꼴에 없어서 직접 그린다). 위아래 두 칸과 불빛 점
export const ServerIco = () => (
  <span className="icon" aria-hidden="true">
    <svg width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round">
      <rect x="2" y="2.5" width="14" height="5" rx="1.5" />
      <rect x="2" y="10.5" width="14" height="5" rx="1.5" />
      <path d="M5 5h.01M5 13h.01" strokeWidth="2" />
    </svg>
  </span>
);
