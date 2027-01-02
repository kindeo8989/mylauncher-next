// 모드팩 설치·업데이트가 끝났을 때의 글과, 받는 동안 다른 인스턴스의 플레이를 왜 못 켜는지 (순수 함수, 시험이 본다)
import type { PackState } from '../../pages/instances/types';

// 알림이 사용자가 할 일(치우지 못한 파일, 원래 런처에 남은 악성 모드)을 담고 있는가. 직접 넣은 모드를 남겼거나 바꿨다는 글은 잘못된 것이 아니다. 글은 Rust packs/run.rs·import_local
const needsCare = (note: string | null | undefined) => /못했어요|지워 주세요/.test(note ?? '');

// ↓ 창과 인스턴스 화면이 같은 글을 쓴다. 게임 파일만 못 받았으면(gameNote) "마쳤어요"라고 하지 않고 그 까닭을 적는다.
export function packResultLine(s: PackState, name: string, update: boolean): { text: string; bad: boolean } {
  const what = update ? '업데이트' : '설치';
  if (s.state === 'done') {
    const who = s.result?.name ?? name;
    const note = s.result?.gameNote;
    const more = s.result?.note ? ` ${s.result.note}` : ''; // 치우지 못한 옛 파일(할 일이 있다)이나, 직접 넣은 모드를 어떻게 했는지
    const said = onlyGameFailed(note) ? note!.replace(' 플레이를 누르면 이어서 받아요.', '') : note;
    if (note) return { text: `${who}: ${said}${more}`, bad: needsCare(more) || !note.includes('취소') };
    return { text: `'${who}' ${what}를 마쳤어요.${more}`, bad: needsCare(more) };
  }
  if (s.error?.includes('취소')) return { text: `'${name}' ${what}를 취소했어요.`, bad: false };
  return { text: `'${name}' ${what} 실패: ${s.error ?? ''}`, bad: true };
}

// 모드팩은 들어갔고 게임 파일만 못 받은 것(실패·취소): 글 옆의 버튼(resumeLabel)이 게임 파일만 이어서 받는다. 로그인 전에는 플레이 버튼이 없어서 "플레이를 누르면…"은 버튼으로 대신한다.
// 글은 Rust packs/run.rs의 gameNote와 packs/import_local의 하나만 가져온 것
export const onlyGameFailed = (note: string | null | undefined) => /^(모드팩은 (넣었|업데이트했)|파일은 가져왔)어요\. 게임 파일(은 받지 못했| 받기는 취소했)어요/.test(note ?? '');
export const resumeLabel = (bad: boolean) => (bad ? '다시 시도' : '이어서 받기');

// ↓ 창의 [업데이트]·[받기]를 지금 못 누르는 까닭 (누를 수 있으면 undefined)
export function updateWait(s: { packName?: string; playing: boolean; busy: boolean }): string | undefined {
  if (s.packName) return `'${s.packName}' 받기가 끝나면 할 수 있어요.`;
  if (s.playing) return '게임을 끄면 할 수 있어요.';
  return s.busy ? '지금 받는 것이 끝나면 할 수 있어요.' : undefined;
}

// 게임 파일을 못 받고 끝난 뒤에 나머지를 마저 받았으면, 남아 있던 "취소했어요" 글을 다 됐다는 글로 바꾼다
export function packDoneNow(s: PackState, line: { text: string; bad: boolean }, list: { id: string; installed: boolean }[]): { text: string; bad: boolean } {
  const r = s.state === 'done' ? s.result : undefined;
  if (!r?.gameNote || !list.some((i) => i.id === r.instanceId && i.installed)) return line;
  return { text: `'${r.name}' 게임 파일까지 다 받았어요.${r.note ? ` ${r.note}` : ''}`, bad: needsCare(r.note) };
}

// 받는 중인 모드팩이 id 인스턴스의 것이 아니면 그 이름을 돌려준다. target: 받는 것이 들어가는 인스턴스 (새로 설치라 아직 없으면 null)
export function waitingName(pack: { name: string } | null, target: string | null, id: string, gameOn: boolean): string | null {
  return pack && id && target !== id && !gameOn ? pack.name : null;
}
