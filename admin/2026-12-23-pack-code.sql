-- 공지 표에 "모드팩" 분류와 모드팩 공유 코드 칸을 더한다. (Supabase 프로젝트 mylauncher-news)
-- 있는 공지의 내용은 바뀌지 않는다. 읽기·쓰기 규칙(RLS)은 그대로다.
alter table public.notices
  add column pack_code text
  constraint notices_pack_code_check check (pack_code is null or char_length(pack_code) <= 200);

alter table public.notices drop constraint notices_category_check;
alter table public.notices add constraint notices_category_check
  check (category in ('공지', '업데이트', '이벤트', '점검', '모드팩'));
