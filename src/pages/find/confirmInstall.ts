// 모드팩 [설치] 확인 창: 찾기 목록과 상세가 같은 창을 쓴다.
import { getInstances } from '../../lib/instances/instancesStore';
import { confirmRequests } from '../../lib/play/playDialogs';
import { loaderLabel, type PackVersion } from '../instances/types';
import { installConfirmLines, samePackNames } from './installConfirm';

// 수 GB일 수 있어서 시작 전에 이름·버전을 보여 주고 한 번 묻는다. 같은 모드팩이 이미 있으면 알리기만 하고 막지 않는다
export function confirmPackInstall(pack: { provider: string; id: string; title: string }, v: PackVersion, onOk: () => void) {
  confirmRequests.open({
    title: '이 모드팩을 설치할까요?',
    lines: installConfirmLines({
      title: pack.title,
      number: v.number || v.name,
      mc: v.mc[0],
      loader: (v.loaders ?? []).slice(0, 1).map(loaderLabel)[0],
      have: samePackNames(getInstances().list, pack.provider, pack.id),
    }),
    okLabel: '설치',
    onOk,
  });
}
