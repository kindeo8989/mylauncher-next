// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function BackupDialog() {
  return (
    <dialog id="backup-dialog" className="notice-dialog logout-dialog" aria-labelledby="backup-title">
      <div className="notice-dialog-body">
        <h2 id="backup-title">월드를 백업하고 업데이트할까요?</h2>
        {" "}
        <p className="versions" id="backup-desc"></p>
        {" "}
        <p className="versions">
          {"백업은 모드팩 버전이 바뀌는 업데이트 전에 월드(saves 폴더)를 복사해 둬요. 최근 "}
          <b id="backup-keep"></b>
          개만 남기고, 월드가 크면 시간과 디스크 공간을 써요. 설정에서 언제든 끄고 켤 수 있어요.
        </p>
        {" "}
        <p className="versions" id="backup-where"></p>
        {" "}
        <div className="logout-foot">
          <button className="secondary-button" id="backup-skip" type="button">백업 없이 계속</button>
          {" "}
          <button id="backup-on" type="button">백업 켜고 계속</button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(BackupDialog);
