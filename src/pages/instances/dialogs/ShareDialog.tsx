// 인스턴스 ⋯ 메뉴 › 공유·멀티플레이: [모드팩 공유] 공유 코드 · 초대 링크(없으면 이유와 내보내기) / [같이 플레이] 친구와 같이 하기(e4mc) · 내 PC에 서버 만들기를 한 창에.
// 할 일(복사·켜기·만들기)은 InstanceMenu가 넘겨 준다. 누르면 창을 닫고 그 일을 한다.
import { useDialog } from "../parts";

// 줄 key로 묶음을 나눈다. 줄이 하나도 없는 묶음은 제목도 숨긴다
const GROUPS = [
  { title: "모드팩 공유", keys: ["code", "link", "file"] },
  { title: "같이 플레이", keys: ["e4mc", "server"] },
];

export interface ShareRow {
  key: string;
  title: string;
  sub: string;
  label: string;
  run: () => void;
  off?: boolean;
}

export default function ShareDialog({ open, rows, onClose }: { open: boolean; rows: ShareRow[]; onClose: () => void }) {
  const ref = useDialog(open);
  return (
    <dialog ref={ref} className="notice-dialog inst-dialog share-dialog" aria-labelledby="share-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="share-title">공유·멀티플레이</h2>
        {GROUPS.map((g) => {
          const list = rows.filter((r) => g.keys.includes(r.key));
          if (!list.length) return null;
          return (
            <section key={g.title} className="share-group" aria-label={g.title}>
              <h3 className="share-group-title">{g.title}</h3>
              <div className="share-list">
                {list.map((r) => (
                  <div key={r.key} className="share-row">
                    <span className="share-text">
                      <strong>{r.title}</strong>
                      <small>{r.sub}</small>
                    </span>
                    <button
                      type="button"
                      className="outline-button"
                      aria-label={`${r.title} ${r.label}`}
                      disabled={r.off}
                      onClick={() => {
                        onClose();
                        r.run();
                      }}
                    >
                      {r.label}
                    </button>
                  </div>
                ))}
              </div>
            </section>
          );
        })}
        <div className="logout-foot">
          <button type="button" className="secondary-button" onClick={onClose}>
            닫기
          </button>
        </div>
      </div>
    </dialog>
  );
}
