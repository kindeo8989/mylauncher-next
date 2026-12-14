// 모드 칸 도구 줄의 [+]: 파일에서 추가 · GitHub 릴리스에서 넣기 · 다른 인스턴스와 비교(한쪽에만 있는 모드 가져오기) · 섞기(MergeDialog) · 악성코드 검사(dialogs/MalwareDialog). 옆의 타임머신 버튼도 여기서 그린다.
// (예전엔 둘 다 인스턴스 ⋯ 메뉴에 있었다. 모드를 바꾸는 일이라 모드 칸으로 옮김)
import { useEffect, useRef, useState } from 'react';
import { G, Ico } from '../../components/Ico';
import { focusFirstItem, onMenuKeyDown } from '../../lib/menuKeys';
import { useDrop } from '../../lib/useDrop';
import { scanMalware } from '../../lib/mods/malware';
import CompareDialog from './dialogs/CompareDialog';
import GithubModDialog from './dialogs/GithubModDialog';
import MergeDialog from './dialogs/MergeDialog';
import TimeMachineDialog from './dialogs/TimeMachineDialog';
import type { AskUser } from './tabs/InstanceTabs';
import type { Instance } from './types';

export default function ModsAddMenu({ inst, locked, askUser, onFile }: { inst: Instance; locked: boolean; askUser: AskUser; onFile: () => void }) {
  const d = useDrop();
  const menu = useRef<HTMLDivElement>(null);
  const [github, setGithub] = useState(false);
  const [timeTravel, setTimeTravel] = useState(false);
  const [comparing, setComparing] = useState(false);
  const [merging, setMerging] = useState(false);
  useEffect(() => {
    if (d.open) focusFirstItem(menu.current);
  }, [d.open]);
  const go = (fn: () => void) => () => {
    d.close();
    fn();
  };

  return (
    <>
      <button type="button" className="fm-sq" title="되돌리기: 모드·설정을 바꾸기 전 상태로 되돌려요" aria-label="되돌리기" onClick={() => setTimeTravel(true)}>
        <Ico g={''} />
      </button>
      <span className="top-wrap" ref={d.wrap}>
        <button type="button" className="fm-sq" title="모드 추가" aria-label="모드 추가" aria-haspopup="menu" aria-expanded={d.open} disabled={locked} onClick={d.toggle}>
          <Ico g={G.plus} />
        </button>
        {!d.hidden && (
          <div
            className={`drop drop-menu m-drop${d.closing ? ' closing' : ''}`}
            role="menu"
            ref={(el) => {
              menu.current = el;
              d.panel.current = el;
            }}
            onKeyDown={onMenuKeyDown}
          >
            <button type="button" role="menuitem" title="이 창으로 끌어다 놓아도 돼요. 같은 이름은 덮어쓰지 않아요" onClick={go(onFile)}>
              <Ico g={G.file} />
              파일에서 추가
            </button>
            <button type="button" role="menuitem" onClick={go(() => setGithub(true))}>
              <Ico g={G.down} />
              GitHub 릴리스에서 넣기
            </button>
            <button type="button" role="menuitem" onClick={go(() => setComparing(true))}>
              <Ico g={''} />
              다른 인스턴스와 비교
            </button>
            <button type="button" role="menuitem" title="두 인스턴스의 모드를 합친 새 인스턴스를 만들어요. 원래 둘은 그대로 둬요" onClick={go(() => setMerging(true))}>
              <Ico g={''} />
              다른 인스턴스와 섞기
            </button>
            <button type="button" role="menuitem" title="알려진 악성코드(2023 fractureiser 등) 흔적이 있는지 이 인스턴스의 모드를 살펴봐요" onClick={go(() => void scanMalware(inst.id, inst.name))}>
              <Ico g={''} />
              악성코드 검사
            </button>
          </div>
        )}
      </span>
      <CompareDialog inst={inst} open={comparing} onClose={() => setComparing(false)} />
      <MergeDialog inst={inst} open={merging} onClose={() => setMerging(false)} />
      <GithubModDialog inst={inst} open={github} onClose={() => setGithub(false)} askUser={askUser} />
      <TimeMachineDialog inst={inst} open={timeTravel} onClose={() => setTimeTravel(false)} askUser={askUser} />
    </>
  );
}
