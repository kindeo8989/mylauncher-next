// 창이 닫히며 흐려지는 동안 보일 마지막 값. 닫는 순간 값이 비면(null) 내용이 먼저 사라지거나 글이 바뀌어 보인다.
// 열려 있을 때는 그 값, 닫히면(null) 마지막 값을 돌려준다. 그릴 때만 쓰고, 일을 할 때는 원래 값을 쓴다.
// 값은 그릴 때마다 새로 만든 객체가 아니어야 한다 (글자·숫자·상태에 든 객체).
import { useEffect, useState } from 'react';

export function useLast<T>(value: T | null): T | null {
  const [last, setLast] = useState(value);
  useEffect(() => {
    if (value !== null) setLast(value);
  }, [value]);
  return value ?? last;
}
