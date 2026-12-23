// 모드팩 [설치]·[서버 파일 받기] 확인 창: 찾기 목록과 상세가 같은 창을 쓴다.
import { getInstances } from '../../lib/instances/instancesStore';
import { confirmRequests } from '../../lib/play/playDialogs';
import { loaderLabel, type PackVersion } from '../instances/types';
import { installConfirmLines, samePackNames, serverConfirmLines } from './installConfirm';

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

// 이 모드팩으로 내 PC에 서버를 만들지 묻는다
export function confirmPackServer(pack: { title: string }, v: PackVersion, onOk: () => void) {
  confirmRequests.open({
    title: '이 모드팩으로 서버를 만들까요?',
    lines: serverConfirmLines({ title: pack.title, number: v.number || v.name, mc: v.mc[0], loader: (v.loaders ?? []).slice(0, 1).map(loaderLabel)[0] }),
    okLabel: '서버 만들기',
    onOk,
  });
}
