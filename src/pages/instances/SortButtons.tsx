// 인스턴스 목록의 정렬 단추. 좁은 창·큰 글자에서도 한 줄이 되게 보이는 글은 짧게, 설명(title·화면 읽기)은 "순"까지 적는다.
export type Sort = 'recent' | 'time' | 'name';

const SORT: [Sort, string, string][] = [
  ['recent', '최근', '최근 순'],
  ['time', '많이', '많이 한 순'],
  ['name', '이름', '이름순'],
];

export default function SortButtons({ sort, onSort }: { sort: Sort; onSort: (sort: Sort) => void }) {
  return (
    <div className="ip-sort" role="group" aria-label="정렬">
      {SORT.map(([id, label, full]) => (
        <button key={id} type="button" className={sort === id ? 'on' : ''} aria-pressed={sort === id} aria-label={full} title={full} onClick={() => onSort(id)}>
          {label}
        </button>
      ))}
    </div>
  );
}
