// 전체 설정 › 화면 › 위쪽 메뉴: 메뉴 줄의 순서를 바꾸고 화면을 숨긴다. 홈은 맨 앞에 늘 있고, 설정·빠른 찾기·계정은 이 줄이 아니라서 숨길 수 없다.
// 숨겨도 빠른 찾기(Ctrl+K)로는 간다. 끌기 대신 [↑][↓] 버튼이라 키보드로 똑같이 할 수 있다. 계산은 lib/navLayout.ts.
import { Ico } from '../../components/Ico';
import { moveNav, setNavHidden, type NavLayout } from '../../lib/navLayout';
import { useServersShown } from '../../lib/play/serverStore';
import { setNav, useNav } from '../../lib/settings/navStore';
import { showToast } from '../../lib/toast';
import { Switch } from './parts';
import { Row } from './sheet';

const LABEL = { instances: '인스턴스', servers: '서버', find: '찾기', news: '소식' } as const;

export default function MenuEditCard() {
  const nav = useNav();
  const off = useServersShown() ? [] : (['servers'] as const); // 만든 서버가 없으면 서버는 메뉴에 없다
  const rows = nav.order.filter((p) => !(off as readonly string[]).includes(p));
  const change = (next: NavLayout, label: string) => {
    const before = nav;
    setNav(next);
    const topic = ['card:nav']; // 옛 되돌리기는 이 카드를 통째로 되살리므로 새 안내가 오면 버린다
    showToast(label, false, { label: '되돌리기', run: () => (setNav(before), showToast('되돌렸어요', false, undefined, topic)) }, topic);
  };
  const shown = rows.filter((p) => !nav.hidden.includes(p));
  return (
    <Row col k="메뉴 순서 숨기기 탭 위쪽 줄 사이드바 인스턴스 서버 찾기 소식" title="위쪽 메뉴" desc="순서를 바꾸고 안 쓰는 화면을 숨겨요. 홈은 늘 맨 앞에 있고, 숨긴 화면도 Ctrl+K로 갈 수 있어요">
      <ul className="sp-menu-edit" aria-label="위쪽 메뉴 순서">
        <li className="sp-menu-item sp-menu-fixed">
          <span className="sp-menu-name">홈</span>
          <span className="versions">늘 맨 앞</span>
        </li>
        {rows.map((p, i) => {
          const hidden = nav.hidden.includes(p);
          return (
            <li key={p} className="sp-menu-item">
              <span className={hidden ? 'sp-menu-name off' : 'sp-menu-name'}>{LABEL[p]}</span>
              <span className="sp-menu-btns">
                <button type="button" className="outline-button" aria-label={`${LABEL[p]} 위로`} disabled={i === 0} onClick={() => change(moveNav(nav, p, -1, off), `${LABEL[p]}: 위로 옮겼어요`)}>
                  <Ico g={'\uE74A'} />
                </button>
                <button type="button" className="outline-button" aria-label={`${LABEL[p]} 아래로`} disabled={i === rows.length - 1} onClick={() => change(moveNav(nav, p, 1, off), `${LABEL[p]}: 아래로 옮겼어요`)}>
                  <Ico g={'\uE74B'} />
                </button>
              </span>
              <Switch
                id={`set-nav-${p}`}
                label={`${LABEL[p]} 보이기`}
                checked={!hidden}
                disabled={!hidden && shown.length <= 1}
                onChange={(v) => change(setNavHidden(nav, p, !v), `${LABEL[p]}: ${v ? '보여요' : '숨겼어요'}`)}
              />
            </li>
          );
        })}
      </ul>
    </Row>
  );
}
