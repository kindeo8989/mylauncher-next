// 화면 부품을 실제로 그려서 사용자가 보는 동작을 확인한다 (npm run test:render).
import test, { afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import ErrorBoundary from '../../src/components/ErrorBoundary';
import { EmptyState } from '../../src/components/EmptyState';
import RamSlider, { type RamRange } from '../../src/components/RamSlider';
import { Switch } from '../../src/components/Switch';

afterEach(cleanup);

const range: RamRange = { totalRam: 16384, ramStep: 512, floor: 1024, ceiling: 12288, recommendedRam: 4096 };

function Boom(): never {
  throw new Error('깨짐');
}

test('ErrorBoundary: 안쪽이 깨지면 그 자리에만 대체 화면을 보인다', () => {
  const log = console.error;
  console.error = () => {}; // React가 찍는 오류 로그는 시험 출력에서 숨긴다
  try {
    render(
      <div>
        <p>바깥 글</p>
        <ErrorBoundary fallback={<p>대체 화면</p>}>
          <Boom />
        </ErrorBoundary>
      </div>,
    );
  } finally {
    console.error = log;
  }
  assert.ok(screen.getByText('대체 화면'));
  assert.ok(screen.getByText('바깥 글'), '바깥은 그대로 남는다');
});

test('ErrorBoundary: 멀쩡하면 안쪽을 그대로 보인다', () => {
  render(
    <ErrorBoundary fallback={<p>대체 화면</p>}>
      <p>정상</p>
    </ErrorBoundary>,
  );
  assert.ok(screen.getByText('정상'));
  assert.equal(screen.queryByText('대체 화면'), null);
});

test('EmptyState: 제목·설명·버튼을 보이고, 제목이 없으면 제목 줄을 만들지 않는다', () => {
  const { container, rerender } = render(
    <EmptyState title="인스턴스가 없어요" role="status">
      <p>하나 만들어 보세요</p>
      <button type="button">만들기</button>
    </EmptyState>,
  );
  assert.equal(screen.getByRole('status').className, 'cv-empty');
  assert.ok(screen.getByRole('heading', { name: '인스턴스가 없어요' }));
  assert.ok(screen.getByRole('button', { name: '만들기' }));
  rerender(<EmptyState className="x">내용만</EmptyState>);
  assert.equal(container.querySelector('h2'), null);
  assert.equal(container.firstElementChild?.className, 'cv-empty x');
});

test('Switch: 누르면 바뀔 값을 알리고, disabled를 따른다', () => {
  const seen: boolean[] = [];
  const { rerender } = render(<Switch label="자동 업데이트" checked={false} onChange={(v) => seen.push(v)} />);
  const sw = screen.getByRole('switch', { name: '자동 업데이트' }) as HTMLInputElement;
  assert.equal(sw.checked, false);
  fireEvent.click(sw);
  assert.deepEqual(seen, [true]);
  rerender(<Switch label="자동 업데이트" checked={true} onChange={(v) => seen.push(v)} />);
  assert.equal((screen.getByRole('switch') as HTMLInputElement).checked, true);
  rerender(<Switch label="자동 업데이트" checked={true} disabled onChange={(v) => seen.push(v)} />);
  assert.equal((screen.getByRole('switch') as HTMLInputElement).disabled, true, '비활성이면 눌리지 않게 막힌다');
});

test('RamSlider: 범위·값을 읽어 주는 글을 달고, 움직이면 MB 숫자를 알린다', () => {
  const moved: number[] = [];
  const committed: number[] = [];
  render(<RamSlider range={range} value={4096} label="최대 메모리" onInput={(mb) => moved.push(mb)} onCommit={(mb) => committed.push(mb)} />);
  const slider = screen.getByRole('slider', { name: '최대 메모리' }) as HTMLInputElement;
  assert.equal(slider.min, '1024');
  assert.equal(slider.max, '12288');
  assert.equal(slider.step, '512');
  assert.equal(slider.getAttribute('aria-valuetext'), '4GB');
  fireEvent.change(slider, { target: { value: '6144' } });
  assert.deepEqual(moved, [6144]);
  assert.deepEqual(committed, [6144], '놓았을 때(change)도 알린다');
});

test('RamSlider: PC 메모리 정보가 아직 없어도 깨지지 않고 눈금이 없다', () => {
  const { container } = render(<RamSlider range={null} value={0} label="최대 메모리" onInput={() => {}} />);
  assert.ok(screen.getByRole('slider', { name: '최대 메모리' }));
  assert.equal(container.querySelectorAll('.ram-ticks span').length, 0);
});
