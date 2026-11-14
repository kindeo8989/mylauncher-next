// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function MemoryDialog() {
  return (
    <dialog id="memory-dialog" className="notice-dialog logout-dialog" aria-labelledby="memory-title">
      <div className="notice-dialog-body">
        <h2 id="memory-title">메모리가 부족할 수 있어요</h2>
        {" "}
        <p className="versions" id="memory-desc"></p>
        {" "}
        <div className="logout-foot">
          <button className="secondary-button" id="memory-keep" type="button">그대로 시작</button>
          {" "}
          <button id="memory-apply" type="button"></button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(MemoryDialog);
