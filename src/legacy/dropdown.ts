
// 선택 목록(<select>)을 우리 모양의 메뉴로 바꾼다: 설정 > 테마의 목록, 설정 > 최소 메모리, 백업에서 월드 복원 창의 목록.
// 기본 <select>는 펼침·닫힘 애니메이션과 디자인을 바꿀 수 없어서, 진짜 <select>는 숨겨 두고(값은 계속 여기에 저장된다) 그 위에 버튼과 목록을 얹는다.
// 목록(option)을 화면 코드가 나중에 바꿔도(replaceChildren) 지켜보다가 메뉴를 다시 만든다.
(document.querySelectorAll<HTMLElement>('.look-rows select, #set-min-ram, #restore-backup-select, #restore-world-select') as NodeListOf<HTMLSelectElement>).forEach((select) => {
  const wrap = document.createElement('div');
  wrap.className = 'dd';
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'dd-button';
  button.setAttribute('aria-haspopup', 'listbox');
  button.setAttribute('aria-expanded', 'false');
  button.setAttribute('aria-label', select.getAttribute('aria-label') || '');
  const label = document.createElement('span');
  button.append(label);
  const list = document.createElement('ul');
  list.className = 'dd-list dd-scroll';
  list.setAttribute('role', 'listbox');
  list.hidden = true;

  let items: HTMLElement[] = [];
  // option을 읽어 목록 항목을 새로 만든다 (처음 한 번, 그리고 화면 코드가 option을 바꿀 때마다)
  const build = () => {
    items = [...select.options].map((option) => {
      const item = document.createElement('li');
      item.className = 'dd-item';
      item.setAttribute('role', 'option');
      item.dataset.value = option.value;
      item.textContent = option.textContent;
      return item;
    });
    list.replaceChildren(...items);
  };

  select.hidden = true;
  select.after(wrap);
  wrap.append(button, list);

  // 지금 선택된 값을 버튼 글자와 목록 표시에 맞춘다
  const sync = () => {
    items.forEach((item) => item.setAttribute('aria-selected', String(item.dataset.value === select.value)));
    const chosen = items.find((item) => item.dataset.value === select.value);
    label.textContent = chosen ? chosen.textContent : '';
    button.disabled = select.disabled;
  };
  build();
  sync();
  select.addEventListener('change', sync);
  select.addEventListener('dd-sync', sync); // 코드에서 값을 바꾼 뒤(기본으로 되돌리기)에 불러서 표시를 맞춘다
  // option이 바뀌거나 select가 꺼지고 켜지면 메뉴도 따라간다 (값을 정하는 코드는 같은 순간에 끝나서, 이 알림이 올 때는 이미 맞다)
  new MutationObserver(() => {
    build();
    sync();
  }).observe(select, { childList: true, subtree: true, attributes: true, attributeFilter: ['disabled'] });

  let token = 0;
  const isOpen = () => !list.hidden && !list.classList.contains('closing');

  // 목록은 popover(맨 위 층)로 띄운다: 설정 화면·창(dialog)의 안쪽 스크롤 칸에 잘리지 않고, 창의 움직임(transform)·흐림에 위치가 끌려가지 않는다.
  // 맨 위 층의 위치는 늘 화면 기준이라 버튼 좌표를 그대로 쓴다. 버튼 바로 아래(자리가 모자라면 위)에 두고, 높이는 남은 자리에 맞춘다.
  // 폭은 버튼 폭 이상으로 글자에 맞추고(긴 글자가 줄바꿈되지 않게), 버튼이 화면 오른쪽 절반이면 오른쪽 끝을 맞춰서 창 밖으로 나가지 않게 한다.
  list.setAttribute('popover', 'manual');
  function place() {
    const rect = button.getBoundingClientRect();
    const below = window.innerHeight - rect.bottom - 18;
    const above = rect.top - 18;
    const flip = below < 160 && above > below;
    const alignRight = rect.left + rect.width / 2 > window.innerWidth / 2;
    Object.assign(list.style, {
      position: 'fixed',
      left: alignRight ? 'auto' : `${rect.left}px`,
      right: alignRight ? `${window.innerWidth - rect.right}px` : 'auto',
      width: 'max-content',
      minWidth: `${rect.width}px`,
      maxWidth: `${Math.min(420, window.innerWidth - 24)}px`,
      top: flip ? 'auto' : `${rect.bottom + 6}px`,
      bottom: flip ? `${window.innerHeight - rect.top + 6}px` : 'auto',
      maxHeight: `${Math.max(120, Math.min(240, flip ? above : below))}px`,
    });
    wrap.classList.toggle('dd-up', flip);
  }

  function open() {
    document.dispatchEvent(new CustomEvent('dd-close-others', { detail: wrap }));
    token += 1; // 닫히는 중이었다면 그 닫기는 취소된다
    list.classList.remove('closing');
    place();
    list.hidden = false;
    if (!list.matches(':popover-open')) list.showPopover();
    button.setAttribute('aria-expanded', 'true');
    // 고른 항목이 보이게 목록 안에서만 굴린다 (뒤의 창까지 굴리지 않는다)
    const chosen = items.find((item) => item.getAttribute('aria-selected') === 'true');
    if (chosen && chosen.offsetTop + chosen.offsetHeight > list.clientHeight) list.scrollTop = chosen.offsetTop - 8;
  }

  // 바로 숨기지 않고 사라지는 애니메이션(.closing)이 끝난 뒤에 숨긴다
  async function close() {
    button.setAttribute('aria-expanded', 'false');
    if (!isOpen()) return;
    const mine = (token += 1);
    list.classList.add('closing');
    await Promise.all(list.getAnimations().map((animation) => animation.finished.catch(() => {})));
    if (token !== mine) return; // 그 사이에 다시 열렸다
    list.classList.remove('closing');
    list.hidden = true;
    if (list.matches(':popover-open')) list.hidePopover();
  }

  function choose(value: string) {
    if (select.value !== value) {
      select.value = value;
      select.dispatchEvent(new Event('change')); // settings.ts가 이 신호를 듣고 바로 적용·저장한다
    }
    close();
  }

  button.addEventListener('click', (event) => {
    event.stopPropagation();
    if (isOpen()) close();
    else open();
  });
  list.addEventListener('click', (event) => {
    const item = ((event.target as HTMLElement).closest('.dd-item') as HTMLElement | null);
    if (item) choose(item.dataset.value ?? '');
  });
  document.addEventListener('click', (event) => {
    if (!wrap.contains((event.target as Node))) close();
  });
  document.addEventListener('dd-close-others', (event) => {
    if ((event as CustomEvent).detail !== wrap) close();
  });
  // 목록은 화면 기준(fixed)이라, 뒤의 칸이 스크롤되거나 창 크기가 바뀌면 버튼과 어긋난다: 닫는다
  document.addEventListener(
    'scroll',
    (event) => {
      if (isOpen() && !list.contains((event.target as Node))) close();
    },
    true,
  );
  window.addEventListener('resize', close);
  // 설정 탭을 옮기거나 화면이 바뀌면 열린 채로 남지 않게 닫는다
  window.addEventListener('blur', close);

  // 키보드: ↑↓로 고르고 Enter/Space로 확정, Esc는 이 목록만 닫는다 (설정 화면·창까지 닫히지 않게 막는다)
  button.addEventListener('keydown', (event) => {
    const index = items.findIndex((item) => item.dataset.value === select.value);
    if (event.key === 'Escape' && isOpen()) {
      event.preventDefault(); // 창(dialog)은 Esc의 기본 동작으로 닫히므로 이것도 막아야 한다
      event.stopPropagation();
      event.stopImmediatePropagation();
      close();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (!isOpen()) return open();
      const next = items[Math.max(0, Math.min(items.length - 1, index + (event.key === 'ArrowDown' ? 1 : -1)))];
      if (!next) return;
      // 고른 뒤에도 목록은 열어 둔다 (연달아 고를 수 있게)
      select.value = next.dataset.value ?? '';
      select.dispatchEvent(new Event('change'));
      // 고른 항목이 목록 안에서 보이게 굴린다
      if (next.offsetTop < list.scrollTop) list.scrollTop = next.offsetTop - 8;
      else if (next.offsetTop + next.offsetHeight > list.scrollTop + list.clientHeight) list.scrollTop = next.offsetTop + next.offsetHeight - list.clientHeight + 8;
    }
  });
});
