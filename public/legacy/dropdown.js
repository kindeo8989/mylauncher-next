// @ts-check
// 설정 > 테마의 선택 목록을 우리 모양의 메뉴로 바꾼다. 기본 <select>는 펼침·닫힘 애니메이션과 디자인을 바꿀 수 없어서,
// 진짜 <select>는 숨겨 두고(값은 계속 여기에 저장된다) 그 위에 버튼과 목록을 얹는다.
/** @type {NodeListOf<HTMLSelectElement>} */ (document.querySelectorAll('.look-rows select')).forEach((select) => {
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
  list.className = 'dd-list';
  list.setAttribute('role', 'listbox');
  list.hidden = true;

  const items = [...select.options].map((option) => {
    const item = document.createElement('li');
    item.className = 'dd-item';
    item.setAttribute('role', 'option');
    item.dataset.value = option.value;
    item.textContent = option.textContent;
    list.append(item);
    return item;
  });

  select.hidden = true;
  select.after(wrap);
  wrap.append(button, list);

  // 지금 선택된 값을 버튼 글자와 목록 표시에 맞춘다
  const sync = () => {
    items.forEach((item) => item.setAttribute('aria-selected', String(item.dataset.value === select.value)));
    const chosen = items.find((item) => item.dataset.value === select.value);
    label.textContent = chosen ? chosen.textContent : '';
  };
  sync();
  select.addEventListener('change', sync);
  select.addEventListener('dd-sync', sync); // 코드에서 값을 바꾼 뒤(기본으로 되돌리기)에 불러서 표시를 맞춘다

  let token = 0;
  const isOpen = () => !list.hidden && !list.classList.contains('closing');

  function open() {
    document.dispatchEvent(new CustomEvent('dd-close-others', { detail: wrap }));
    token += 1; // 닫히는 중이었다면 그 닫기는 취소된다
    list.classList.remove('closing');
    // 화면 아래에 자리가 모자라면 위로 펼친다
    const room = window.innerHeight - button.getBoundingClientRect().bottom;
    wrap.classList.toggle('dd-up', room < list.scrollHeight + 24 && button.getBoundingClientRect().top > room);
    list.hidden = false;
    button.setAttribute('aria-expanded', 'true');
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
  }

  function choose(value) {
    if (select.value !== value) {
      select.value = value;
      select.dispatchEvent(new Event('change')); // settings.js가 이 신호를 듣고 바로 적용·저장한다
    }
    close();
  }

  button.addEventListener('click', (event) => {
    event.stopPropagation();
    if (isOpen()) close();
    else open();
  });
  list.addEventListener('click', (event) => {
    const item = /** @type {HTMLElement | null} */ (/** @type {HTMLElement} */ (event.target).closest('.dd-item'));
    if (item) choose(item.dataset.value);
  });
  document.addEventListener('click', (event) => {
    if (!wrap.contains(/** @type {Node} */ (event.target))) close();
  });
  document.addEventListener('dd-close-others', (event) => {
    if (/** @type {CustomEvent} */ (event).detail !== wrap) close();
  });
  // 설정 탭을 옮기거나 화면이 바뀌면 열린 채로 남지 않게 닫는다
  window.addEventListener('blur', close);

  // 키보드: ↑↓로 고르고 Enter/Space로 확정, Esc는 이 목록만 닫는다 (설정 화면까지 닫히지 않게 막는다)
  button.addEventListener('keydown', (event) => {
    const index = items.findIndex((item) => item.dataset.value === select.value);
    if (event.key === 'Escape' && isOpen()) {
      event.stopPropagation();
      event.stopImmediatePropagation();
      close();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (!isOpen()) return open();
      const next = items[Math.max(0, Math.min(items.length - 1, index + (event.key === 'ArrowDown' ? 1 : -1)))];
      // 고른 뒤에도 목록은 열어 둔다 (연달아 고를 수 있게)
      select.value = next.dataset.value;
      select.dispatchEvent(new Event('change'));
    }
  });
});
