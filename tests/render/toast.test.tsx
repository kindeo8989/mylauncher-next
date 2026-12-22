// 안내를 실제로 그려서 Ctrl+Z를 두 번 눌러 본다 (npm run test:render).
import test, { afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import Toast from '../../src/components/Toast';
import { showToast } from '../../src/lib/toast';

afterEach(cleanup);

test('Ctrl+Z 두 번: 되돌린 안내가 바로 떠도 두 번째는 그 앞의 변경을 되돌린다', () => {
  // 안내 부품이 쓰는 브라우저 것들
  globalThis.HTMLTextAreaElement ??= window.HTMLTextAreaElement;
  globalThis.CustomEvent = window.CustomEvent;
  render(<Toast />);
  const done: string[] = [];
  const change = (name: string) =>
    showToast(name, false, {
      label: '되돌리기',
      run: () => {
        done.push(name);
        showToast('되돌렸어요'); // 설정의 되돌리기처럼 바로 새 안내를 띄운다
      },
    });
  act(() => {
    change('첫째');
    change('둘째');
  });
  const undo = () => act(() => void fireEvent.keyDown(document, { key: 'z', ctrlKey: true }));
  undo();
  undo();
  undo();
  assert.deepEqual(done, ['둘째', '첫째']);
  assert.equal(screen.queryByRole('button', { name: /되돌리기/ }), null, '쓴 버튼은 다시 살아나지 않는다');
});
