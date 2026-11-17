// 설정 > 정보의 연결 상태 카드: 홈의 연결 알약·로그 화면의 "연결 진단"과 같은 결과를 보여 준다 (lib/statusStores.ts)
import { useSyncExternalStore } from 'react';
import { NetList } from '../../components/HomePills';
import { getNet, runNetCheck, subscribeNet } from '../../lib/statusStores';

export default function NetInfoCard() {
  const { result, checking } = useSyncExternalStore(subscribeNet, getNet);
  return (
    <div className="card">
      <div className="row">
        <div className="row-text">
          <h2>연결 상태</h2>
          <p className="versions" id="net-info-sub">
            {result ? `마지막 확인: ${new Date(result.checkedAt).toLocaleTimeString('ko-KR', { hour: '2-digit', minute: '2-digit' })}` : '런처가 쓰는 곳에 접속해 볼 수 있어요'}
          </p>
        </div>
        <button className="outline-button" id="net-info-recheck" type="button" disabled={checking} onClick={() => runNetCheck()}>다시 확인</button>
      </div>
      <div className="card-line"></div>
      <div id="net-info-list">
        <NetList result={result} />
      </div>
    </div>
  );
}
