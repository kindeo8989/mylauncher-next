// 설치 화면(InstallPane)의 막대·시간·실패 글 계산 (import 없이 유지: 시험이 직접 읽는다). 값은 packTaskStore.ts가 모아서 화면을 오가도 이어진다.
export interface Track {
  startedAt: number;
  lastAt: number | null; // 인터넷에서 파일 조각을 마지막으로 받은 때 (Rust packs:received가 온 때만 바뀐다. 진행 글자는 받는 것이 없어도 다시 오므로 믿지 않는다)
  files: number | null; // 모드팩의 파일 수
  gameStage: string; // 게임 쪽이 지금 하는 일 ("게임 파일 받는 중" 등)
}
export const newTrack = (now: number): Track => ({ startedAt: now, lastAt: null, files: null, gameStage: '' });

// 런처 기록(game:log)에서 파일 수와 게임 쪽 단계를 읽는다. 글은 Rust packs/run.rs·import_local이 남긴다.
export function trackLog(t: Track, line: string): Track {
  const files = /^모드팩: .* · 파일 (\d+)개$/.exec(line);
  if (files) return { ...t, files: Number(files[1]) };
  const stage = /^ \[게임\] 단계: (.+)$/.exec(line);
  return stage ? { ...t, gameStage: stage[1] } : t;
}

// 인터넷이 끊겨 기다리는 동안 Rust가 진행 글 맨 앞에 붙이는 말 (download.rs NET_WAIT_TEXT와 같아야 한다. 시험이 본다)
export const NET_WAIT = '인터넷 연결을 기다리는 중';
export function splitWait(detail: string): { waiting: boolean; rest: string } {
  if (!detail.startsWith(NET_WAIT)) return { waiting: false, rest: detail };
  return { waiting: true, rest: detail.slice(NET_WAIT.length).replace(/^ · /, '') };
}

export interface Lane {
  key: 'left' | 'game';
  name: string;
  sub: string;
  percent: number;
}
// 둘을 같이 받을 때만 막대 두 개 ("모드팩 42% · 게임 28%", 가져오기는 "복사 10% · 게임 5%"). 하나씩 차례로 하면 빈 목록: 전체 막대만 보인다.
export function lanes(detail: string, t: Track): Lane[] {
  const m = /^(.+) (\d{1,3})% · 게임 (\d{1,3})%$/.exec(splitWait(detail).rest);
  if (!m) return [];
  const left: Lane = { key: 'left', name: m[1] === '복사' ? '파일 복사' : m[1], sub: t.files ? `파일 ${t.files.toLocaleString('ko-KR')}개` : '', percent: Number(m[2]) };
  const p = Number(m[3]);
  const game: Lane = { key: 'game', name: '게임', sub: p >= 100 ? '다 받았어요' : t.gameStage ? `지금 ${t.gameStage}` : '준비하는 중', percent: p };
  return m[1] === '모드팩' && t.files === 0 ? [game] : [left, game];
}

// 멈춘 뒤의 막대 글: 이유에 파일 수가 있으면 그 수를, 다 받은 쪽은 그대로
export function stoppedLanes(list: Lane[], error: string): (Lane & { bad: boolean })[] {
  const n = /파일 (\d+)개를 받지 못했어요/.exec(error)?.[1];
  return list.map((l) => (l.key === 'left' ? { ...l, sub: n ? `파일 ${n}개를 못 받았어요` : '멈췄어요', bad: true } : { ...l, sub: l.percent >= 100 ? '다 받았어요' : '같이 멈췄어요', bad: false }));
}

export function duration(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s}초`;
  const m = Math.floor(s / 60);
  return m < 60 ? `${m}분${s % 60 ? ` ${s % 60}초` : ''}` : `${Math.floor(m / 60)}시간${m % 60 ? ` ${m % 60}분` : ''}`;
}

// "시작한 지 1분 12초 · 마지막으로 받은 지 2초". 받는 단계가 아니면(모드 로더 설치·압축 풀기) 받은 지는 빼서 멈춘 것처럼 보이지 않게 한다.
const FRESH = 10_000;
export function timeLine(t: Track, now: number, text: string, list: Lane[]): string {
  const receiving = list.length ? list.some((l) => l.percent < 100 && !(l.key === 'game' && /로더/.test(t.gameStage))) : /받는 중/.test(text);
  const last = t.lastAt !== null && (receiving || now - t.lastAt < FRESH) ? ` · 마지막으로 받은 지 ${duration(now - t.lastAt)}` : '';
  return `시작한 지 ${duration(now - t.startedAt)}${last}`;
}

// 실패한 뒤 파일이 어떻게 됐는지 (Rust packs/retry.rs의 after)
export type After = 'none' | 'removed' | 'restored' | 'partial';
export function afterText(after: After | undefined, update: boolean): string {
  if (after === 'removed') return '받다 만 모드는 지웠어요. 다시 시도하면 모드는 새로 받고, 게임 파일은 받아 둔 것을 써요.';
  if (after === 'restored') return '모드와 설정은 업데이트하기 전으로 되돌려 놓았어요. 월드는 그대로예요. 다시 시도하면 바뀐 모드를 다시 받아요.';
  if (after === 'partial') return '월드는 그대로예요. 모드가 일부만 바뀌었을 수 있으니 다시 시도해서 끝까지 받아 주세요.';
  return update ? '아직 아무것도 바꾸지 않았어요. 다시 시도하면 처음부터 다시 해요.' : '아직 만든 것이 없어요. 다시 시도하면 처음부터 다시 해요.';
}
// 오류 글에서 두 번 나오는 파일 이름과 영어 오류 이름을 뺀다 (원래 글은 자세한 기록에 있다)
export const shortError = (error: string) =>
  error
    .replace(/마지막 오류: \S+(?: \S+)*? 받기 실패: /, '마지막 오류: ')
    .replace(/: client error \(\w+\)/g, '')
    .trim();
// 이유 한 줄: 되돌렸다는 말은 afterText가 따로 한다
export const reasonOf = (error: string) => shortError(error.replace(/ ?\(업데이트 전 상태로 되돌려 놓았어요\.\)/, ''));
