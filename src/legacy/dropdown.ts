import { createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { Dropdown } from '../components/Dropdown';

// 선택 목록(<select>)을 우리 모양의 메뉴로 바꾼다: 설정 > 테마의 목록, 설정 > 최소 메모리, 백업에서 월드 복원 창의 목록.
// 기본 <select>는 펼침·닫힘 애니메이션과 디자인을 바꿀 수 없어서, 진짜 <select>는 숨겨 두고(값은 계속 여기에 저장된다) 그 위에 React 부품(components/Dropdown.tsx)을 얹는다.
// 목록(option)을 화면 코드가 나중에 바꿔도(replaceChildren) 지켜보다가 메뉴를 다시 그린다.
document.querySelectorAll<HTMLSelectElement>('.look-rows select, #set-min-ram, #restore-backup-select, #restore-world-select').forEach((select) => {
  const host = document.createElement('div');
  host.style.display = 'contents'; // 위치·크기는 부품 안의 .dd가 정한다 (select가 있던 자리에 그대로 놓인다)
  select.hidden = true;
  select.after(host);
  const root = createRoot(host);

  const render = () => {
    root.render(
      createElement(Dropdown, {
        value: select.value,
        options: [...select.options].map((o) => ({ value: o.value, label: o.textContent ?? '' })),
        disabled: select.disabled,
        ariaLabel: select.getAttribute('aria-label') ?? '',
        field: false,
        fit: true,
        liveKeys: true,
        onChange: (value: string) => {
          select.value = value;
          select.dispatchEvent(new Event('change')); // settings.ts가 이 신호를 듣고 바로 적용·저장한다
          render();
        },
      }),
    );
  };
  render();
  select.addEventListener('change', render);
  select.addEventListener('dd-sync', render); // 코드에서 값을 바꾼 뒤(기본으로 되돌리기)에 불러서 표시를 맞춘다
  // option이 바뀌거나 select가 꺼지고 켜지면 메뉴도 따라간다 (값을 정하는 코드는 같은 순간에 끝나서, 이 알림이 올 때는 이미 맞다)
  new MutationObserver(render).observe(select, { childList: true, subtree: true, attributes: true, attributeFilter: ['disabled'] });
});
