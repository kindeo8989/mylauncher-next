// 여러 화면이 같이 쓰는 작은 화면 도우미 (기존 런처 mods·news 코드의 같은 이름 함수를 옮김)

// 새로고침 아이콘 돌리기: 멈출 때는 한 바퀴를 마저 돌고 멈춘다.
const spinTimers = new WeakMap<HTMLElement, number>();
export function startSpin(button: HTMLElement) {
  clearTimeout(spinTimers.get(button));
  button.classList.add('spinning');
}
export function stopSpin(button: HTMLElement) {
  const animation = button.querySelector('.icon')?.getAnimations()[0];
  // 화면에 안 보이거나 움직임을 끈 설정이면 돌고 있지 않으니 바로 뗀다
  if (!animation || !animation.effect) {
    button.classList.remove('spinning');
    return;
  }
  const lap = Number(animation.effect.getTiming().duration) || 0;
  const now = Number(animation.currentTime) || 0;
  const left = lap ? lap - (now % lap) : 0;
  spinTimers.set(button, window.setTimeout(() => button.classList.remove('spinning'), left));
}

// 열려 있는 창(dialog) 중 맨 위. 공지 크게보기가 전체 소식 위에 겹쳐 뜨므로 그것이 가장 위다.
// 글자를 적는 칸 안에서 눌렀는지 (체크 상자·슬라이더 같은 칸은 아니다)
export function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target instanceof HTMLInputElement) return !['checkbox', 'radio', 'range', 'button', 'color', 'file'].includes(target.type);
  return target instanceof HTMLTextAreaElement || target.isContentEditable;
}

export function topDialog(): HTMLDialogElement | null {
  const open = [...document.querySelectorAll<HTMLDialogElement>('dialog[open]')];
  return open.find((d) => d.id === 'notice-dialog') || open[open.length - 1] || null;
}

// 창 닫기. 사라지는 움직임은 CSS가 맡는다 (tauri.css "움직임 조정": 닫힌 뒤에도 잠깐 그려 두며 흐려진다).
export async function closeDialog(dialog: HTMLDialogElement) {
  if (!dialog.open) return;
  if (dialog.dataset.busy === 'true') return; // 복원처럼 끝나기 전에 닫으면 안 되는 작업 중에는 닫지 않는다
  dialog.close();
}

// 닫히면 안 되는 창(data-busy)이 열려 있는 동안의 Esc. 브라우저는 사람이 누른 것이 없거나 Esc를 연달아 누르면
// cancel을 막아도 창을 닫아 버리고, 겹친 창은 한꺼번에 닫는다. 그래서 키를 누를 때 미리 막고, 위에 겹친 보통 창만 직접 닫는다.
export function guardBusyDialogs(): () => void {
  const busyOpen = () => document.querySelector('dialog[open][data-busy="true"]');
  const block = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && busyOpen()) e.preventDefault();
  };
  const closeTop = (e: KeyboardEvent) => {
    if (e.key !== 'Escape' || e.repeat || !busyOpen()) return;
    if (document.querySelector('dialog[open] [aria-haspopup][aria-expanded="true"]')) return; // 창 안의 작은 메뉴만 닫힌다
    const top = document.activeElement?.closest<HTMLDialogElement>('dialog[open]') ?? topDialog(); // 초점은 맨 위 창 안에 있다
    if (top) void closeDialog(top); // 닫히면 안 되는 창이면 closeDialog가 그대로 둔다
  };
  window.addEventListener('keydown', block, true);
  document.addEventListener('keydown', closeTop);
  return () => {
    window.removeEventListener('keydown', block, true);
    document.removeEventListener('keydown', closeTop);
  };
}

// 닫힌 창의 사라지는 움직임이 끝난 뒤에 할 일 (창을 React에서 바로 빼면 흐려지기 전에 확 사라진다)
export function afterFade(dialog: HTMLDialogElement | null, done: () => void) {
  if (!dialog) return done();
  // 닫힘 직후 다음 그림에서 움직임이 시작되므로 한 번 기다렸다가 모은다 (::backdrop 포함)
  requestAnimationFrame(() => {
    const running = dialog.getAnimations({ subtree: true });
    Promise.all(running.map((a) => a.finished.catch(() => undefined))).then(() => done());
  });
}
