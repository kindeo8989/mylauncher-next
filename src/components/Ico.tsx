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
  chevDown: '',
  filter: '',
} as const;
