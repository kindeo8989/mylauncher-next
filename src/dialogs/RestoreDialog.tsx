// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function RestoreDialog() {
  return (
    <dialog id="restore-dialog" className="notice-dialog logout-dialog" aria-labelledby="restore-title">
      <div className="notice-dialog-body">
        <h2 id="restore-title">백업에서 월드 복원</h2>
        {" "}
        <p className="versions" id="restore-empty" hidden>복원할 백업이 아직 없어요. 설정에서 월드 백업을 켜 두면, 모드팩 업데이트 전에 자동으로 만들어져요.</p>
        {" "}
        <div id="restore-fields">
          <label className="restore-field">
            {"백업 "}
            <select className="select-box" id="restore-backup-select"></select>
          </label>
          {" "}
          <label className="restore-field">
            {"월드 "}
            <select className="select-box" id="restore-world-select"></select>
          </label>
          {" "}
          <p className="versions">고른 월드 하나만 백업 내용으로 바뀌어요. 지금 월드는 지워지지 않고 백업 폴더의 restore-before 폴더로 옮겨 두니, 마음이 바뀌면 다시 복원할 수 있어요. 게임이 꺼져 있을 때만 할 수 있어요.</p>
        </div>
        {" "}
        <p className="versions" id="restore-error" hidden></p>
        {" "}
        <div className="logout-foot">
          <button className="secondary-button" id="restore-cancel" type="button">닫기</button>
          {" "}
          <button id="restore-ok" type="button">복원</button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(RestoreDialog);
