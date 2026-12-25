// 전체 설정 › 홈 › 홈 배치: 소식 판·서버 알약·인스턴스 선반·플레이 자리·관리 버튼을 옮기거나 숨긴다.
// 자유롭게 끄는 방식이 아니라 정해진 자리 몇 개 중에서 고른다 (창 크기가 달라도 겹치지 않게). 플레이 버튼은 숨길 수 없다.
// 값은 public/theme.js(LOOK_CHOICES)가 저장하고 <html>에 표시(class)를 붙이면 CSS(shell/02-home.css)가 자리를 바꾼다.
import { useEffect, useState } from 'react';
import { showToast } from '../../lib/toast';
import { Row, Seg } from './sheet';

type LayoutName = 'launcherHomeNews' | 'launcherHomePills' | 'launcherHomeShelf' | 'launcherHomePlay' | 'launcherHomeManage';
interface Spec {
  name: LayoutName;
  k: string; // 설정 찾기용 낱말
  title: string;
  desc: string;
  options: { value: string; label: string }[];
}

const SHOW = [
  { value: 'show', label: '보이기' },
  { value: 'off', label: '숨기기' },
];

const SPECS: Spec[] = [
  {
    name: 'launcherHomeNews',
    k: '소식 판 공지 뉴스 카드 위치',
    title: '소식 판',
    desc: '홈 위쪽의 소식 카드예요. 숨겨도 위쪽 [소식]에서 볼 수 있어요',
    options: [
      { value: 'right', label: '오른쪽' },
      { value: 'left', label: '왼쪽' },
      { value: 'off', label: '숨기기' },
    ],
  },
  { name: 'launcherHomePills', k: '알약 서버 연결 업데이트 상태 표시', title: '서버·업데이트 알약', desc: '이름 위의 작은 상태 표시예요', options: SHOW },
  { name: 'launcherHomeShelf', k: '선반 인스턴스 목록 아래 줄', title: '인스턴스 선반', desc: '숨겨도 ←→ 키로 고르고, 위쪽 [인스턴스]에서 열 수 있어요', options: SHOW },
  {
    name: 'launcherHomePlay',
    k: '플레이 버튼 자리 위치 왼쪽 오른쪽',
    title: '플레이 자리',
    desc: '플레이 버튼은 숨길 수 없어요',
    options: [
      { value: 'right', label: '오른쪽' },
      { value: 'left', label: '왼쪽' },
    ],
  },
  { name: 'launcherHomeManage', k: '관리 버튼 인스턴스 설정', title: '관리 버튼', desc: '플레이 옆의 [관리] 버튼이에요', options: SHOW },
];

const TOPIC = ['card:layout']; // 옛 되돌리기는 배치를 통째로 되살리므로 새 안내가 오면 버린다

// seq: 다른 곳(테마 코드 적용·홈 기본값으로)에서 배치를 바꿨을 때 올라간다
export default function HomeLayoutCard({ seq }: { seq: number }) {
  const read = () => Object.fromEntries(SPECS.map((s) => [s.name, window[s.name].get()])) as Record<LayoutName, string>;
  const [values, setValues] = useState(read);
  useEffect(() => setValues(read()), [seq]); // eslint-disable-line react-hooks/exhaustive-deps
  const pick = (spec: Spec, value: string) => {
    const before = window.launcherLookChoices.getAll();
    window[spec.name].set(value);
    setValues(read());
    const label = spec.options.find((o) => o.value === value)?.label;
    showToast(`${spec.title}: ${label}`, false, {
      label: '되돌리기',
      run: () => {
        window.launcherLookChoices.setAll(before);
        setValues(read());
        showToast('되돌렸어요', false, undefined, TOPIC);
      },
    }, TOPIC);
  };
  const isDefault = window.launcherLookChoices.isLayoutDefault();
  const reset = () => {
    const before = window.launcherLookChoices.getAll();
    window.launcherLookChoices.resetLayout();
    setValues(read());
    showToast('홈 배치를 기본으로 돌렸어요', false, {
      label: '되돌리기',
      run: () => {
        window.launcherLookChoices.setAll(before);
        setValues(read());
        showToast('되돌렸어요', false, undefined, TOPIC);
      },
    }, TOPIC);
  };
  return (
    <>
      <h3 id="g-layout">홈 배치</h3>
      <div className="sp-card">
        {SPECS.map((s) => (
          <Row key={s.name} k={s.k} title={s.title} desc={s.desc}>
            <Seg className="equal" label={s.title} value={values[s.name]} options={s.options} onPick={(v) => pick(s, v)} />
          </Row>
        ))}
        <Row k="기본 배치 되돌리기 초기화" title="기본 배치로" desc="소식 판은 오른쪽, 나머지는 모두 보이게 돌려요">
          <button type="button" className="sp-b" disabled={isDefault} onClick={reset}>
            기본 배치로
          </button>
        </Row>
      </div>
    </>
  );
}
