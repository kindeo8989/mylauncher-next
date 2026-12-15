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

// 카드 아이콘 (card-duel 칸. 글꼴에 없어서 직접 그린다). 겹친 카드 두 장
export const CardsIco = ({ size = 18 }: { size?: number }) => (
  <span className="icon" aria-hidden="true">
    <svg width={size} height={size} viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round">
      <rect x="2.5" y="3.5" width="8" height="12" rx="1.5" transform="rotate(-10 6.5 9.5)" />
      <rect x="7.5" y="2.5" width="8" height="12" rx="1.5" transform="rotate(8 11.5 8.5)" />
    </svg>
  </span>
);

// 번역 아이콘 (글꼴에 없어서 직접 그린다). 24칸 그림을 18px로 줄여 그리므로 선 2는 실제로 1.5
export const TranslateIco = () => (
  <span className="icon" aria-hidden="true">
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M4 5h8M8 3v2M6 5c.5 3 2.5 5.5 5.5 7M11 5c-.5 3-3 6-7 8M13 21l4-10 4 10M14.5 18h5" />
    </svg>
  </span>
);

// 바뀐 점 아이콘 (글꼴에 마땅한 것이 없어서 직접 그린다). 귀퉁이가 접힌 종이 + 위의 굵은 줄 + 글줄들
export const ChangelogIco = () => (
  <span className="icon" aria-hidden="true">
    <svg width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
      <path d="M4 1.75h6.5L14 5.25v11H4z" />
      <path d="M10.5 1.75v3.5H14" />
      <path d="M6.5 8h5" strokeWidth="2.5" />
      <path d="M6.5 11h5M6.5 13.5h3.5" />
    </svg>
  </span>
);
