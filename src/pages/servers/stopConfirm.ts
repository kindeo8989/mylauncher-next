// 서버를 멈추거나 다시 시작하거나 강제 종료하기 전에 보여 줄 확인 글 (순수 함수, 시험이 본다)
import type { ConfirmRequest } from '../../lib/play/playDialogs';

export type StopKind = 'stop' | 'restart' | 'kill';

// 강제 종료는 늘 묻고, 멈추기·다시 시작은 접속자가 1명 이상일 때만 묻는다
export function stopConfirm(kind: StopKind, players: number): Omit<ConfirmRequest, 'onOk'> | null {
  if (kind === 'kill') {
    return {
      title: '강제 종료할까요?',
      lines: [
        '월드를 저장하기 전에 꺼질 수 있어요. 최근에 한 일이 사라질 수 있어요.',
        ...(players > 0 ? [`지금 ${players}명이 접속 중이에요. 모두 바로 튕겨요.`] : []),
        '평소에는 [멈추기]를 쓰는 게 안전해요.',
      ],
      okLabel: '강제 종료',
      danger: true,
    };
  }
  if (players < 1) return null;
  return {
    title: kind === 'stop' ? '서버를 멈출까요?' : '서버를 다시 시작할까요?',
    lines: [`지금 ${players}명이 접속 중이에요. ${kind === 'stop' ? '멈추면' : '다시 시작하는 동안'} 모두 서버에서 나가게 돼요.`],
    okLabel: kind === 'stop' ? '멈추기' : '다시 시작',
  };
}
