// 기존 런처(Electron) src/renderer/index.html에서 자동 변환한 모양. 동작은 public/legacy의 화면 코드가 붙인다.
import { memo } from 'react';

function LogoutDialog() {
  return (
    <dialog id="logout-dialog" className="notice-dialog logout-dialog" aria-labelledby="logout-title">
      <div className="notice-dialog-body">
        <h2 id="logout-title">로그아웃할까요?</h2>
        {" "}
        <p className="versions">이 런처에 저장된 로그인 정보를 지워요.</p>
        {" "}
        <label className="logout-option">
          <input type="checkbox" id="logout-clear-browser" />
          {" "}
          <span>
            {" 이 PC에서 마이크로소프트 계정 기록도 지우기 "}
            <small>체크하지 않으면 다음 로그인 때 계정 선택 목록에 바로 보여요.</small>
          </span>
        </label>
        {" "}
        <div className="logout-foot">
          <button className="secondary-button" id="logout-cancel" type="button">취소</button>
          {" "}
          <button className="danger-button" id="logout-ok" type="button">로그아웃</button>
        </div>
      </div>
    </dialog>
  );
}

// 기존 화면 코드가 내용을 직접 바꾸므로 처음 한 번만 그린다.
export default memo(LogoutDialog);
