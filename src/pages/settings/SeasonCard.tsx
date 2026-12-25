// 전체 설정 › 홈 › 계절 효과: 계절(봄~겨울)·기념일(새해·크리스마스·할로윈)에 맞춰 홈에 장식과 은은한 입자를 보여 준다.
// 값은 lib/settings/seasonStore.ts(localStorage), 날짜 계산은 lib/settings/season.ts. 순서: 기념일 > 계절.
import { SEASON_NAMES, type ParticleLevel } from '../../lib/settings/season';
import { setSeasonSettings, useSeasonSettings, useSeasonTheme } from '../../lib/settings/seasonStore';
import { showToast } from '../../lib/toast';
import { Switch } from './parts';
import { Row, Seg } from './sheet';
import { onOff } from './sheet';

const LEVELS = [
  { value: '1', label: '은은하게' },
  { value: '2', label: '보통' },
  { value: '3', label: '많이' },
];

export default function SeasonCard() {
  const s = useSeasonSettings();
  const t = useSeasonTheme();
  const change = (patch: Parameters<typeof setSeasonSettings>[0], label: string) => {
    const before = s;
    setSeasonSettings(patch);
    const topic = ['card:season']; // 옛 되돌리기는 이 카드를 통째로 되살리므로 새 안내가 오면 버린다
    showToast(label, false, { label: '되돌리기', run: () => (setSeasonSettings(before), showToast('되돌렸어요', false, undefined, topic)) }, topic);
  };
  return (
    <>
      <h3 id="g-season">계절 효과</h3>
      <div className="sp-card">
      <Row k="계절 효과 봄 여름 가을 겨울 지금 계절" title="지금은" desc={`${SEASON_NAMES[t.id]}${t.holiday ? ' 기념일' : ''}이에요. 날짜에 따라 저절로 바뀌고, 기념일이 계절보다 먼저예요 (새해 12/31~1/2 · 크리스마스 12/20~26 · 할로윈 10/25~31)`}>
        <span className="versions">{SEASON_NAMES[t.id]}</span>
      </Row>
      <Row k="계절 장식 구석 벚꽃 단풍 눈 쌓인" title="계절 장식" desc="홈 구석의 작은 장식과 겨울의 눈 쌓인 소식 카드예요. 움직이지 않아요">
        <Switch id="set-season-deco" label="계절 장식" checked={s.deco} onChange={(v) => change({ deco: v }, `계절 장식: ${onOff(v)}`)} />
      </Row>
      <Row k="계절 입자 눈 벚꽃잎 낙엽 반딧불 떨어지는 애니메이션" title="계절 입자" desc="홈 배경 위에 가볍게 흩날려요. 홈이 아닌 화면·게임 중·움직임 줄이기·배터리로 돌 때는 멈춰요 (여름 반딧불은 저녁·밤에만)">
        <Switch id="set-season-particles" label="계절 입자" checked={s.particles} onChange={(v) => change({ particles: v }, `계절 입자: ${onOff(v)}`)} />
      </Row>
      <Row k="입자 세기 양 많이 적게" title="입자 세기" desc={s.particles ? '' : '입자가 꺼져 있어요'} className={s.particles ? '' : 'sp-dim'}>
        <Seg label="입자 세기" value={String(s.level)} options={LEVELS} onPick={(v) => change({ level: Number(v) as ParticleLevel }, `입자 세기: ${LEVELS.find((l) => l.value === v)?.label}`)} />
      </Row>
      <Row k="계절 포인트 색 분홍 초록 주황 파랑 자동" title="계절 포인트 색" desc="켜면 계절에 맞는 색(봄 분홍·여름 초록·가을 주황·겨울 파랑)을 포인트 색으로 써요. 인스턴스가 따로 정한 색이 먼저예요. 끄면 고른 포인트 색 그대로예요">
        <Switch id="set-season-accent" label="계절 포인트 색" checked={s.accent} onChange={(v) => change({ accent: v }, `계절 포인트 색: ${onOff(v)}`)} />
      </Row>
      <Row k="기념일 새해 크리스마스 할로윈 장식" title="기념일 장식" desc="기념일 기간에는 계절 대신 기념일 장식·입자를 보여 줘요">
        <Switch id="set-holiday-deco" label="기념일 장식" checked={s.holiday} onChange={(v) => change({ holiday: v }, `기념일 장식: ${onOff(v)}`)} />
      </Row>
      </div>
    </>
  );
}
