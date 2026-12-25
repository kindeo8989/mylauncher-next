// 전체 설정 › 홈 › 시작 화면: 시작 화면에 홈 배경 그림 깔기. 값은 lib/settings/launchStore.ts, 계산은 launchLook.ts.
import { setLaunch, useLaunch } from '../../lib/settings/launchStore';
import { showToast } from '../../lib/toast';
import { Switch } from './parts';
import { Row, onOff } from './sheet';

export default function LaunchCard() {
  const s = useLaunch();
  const change = (patch: Parameters<typeof setLaunch>[0], label: string) => {
    const before = s;
    setLaunch(patch);
    const topic = ['card:launch']; // 옛 되돌리기는 이 카드를 통째로 되살리므로 새 안내가 오면 버린다
    showToast(label, false, { label: '되돌리기', run: () => (setLaunch(before), showToast('되돌렸어요', false, undefined, topic)) }, topic);
  };
  return (
    <>
      <h3 id="g-launch">시작 화면</h3>
      <div className="sp-card">
      <Row k="시작 화면 스플래시 홈 배경 그림 켤 때 업데이트" title="시작 화면에 홈 배경 깔기" desc="런처를 켤 때 잠깐 뜨는 시작 창에 지금 홈 배경의 멈춘 그림을 깔아요. 기본 사진·그림이 아직 없으면 기본 모양이에요">
        <Switch id="set-splash-bg" label="시작 화면에 홈 배경 깔기" checked={s.splashBg} onChange={(v) => change({ splashBg: v }, `시작 화면 그림: ${onOff(v)}`)} />
      </Row>
      </div>
    </>
  );
}
