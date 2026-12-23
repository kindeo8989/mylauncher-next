// 인터넷에서 받는 그림. 못 받으면 깨진 표시 대신 fallback(기본 그림·글자, 없으면 아무것도)을 보이고, 인터넷이 돌아오면 다시 바꾼다.
// 언제 다시 받을지는 lib/netImages.ts.
import { useEffect, useState, type ImgHTMLAttributes, type ReactNode } from 'react';
import { waitForImage } from '../lib/netImages';

export function useNetImage(src: string | null | undefined): { ok: boolean; onError: () => void } {
  const [bad, setBad] = useState<string | null>(null);
  const failed = Boolean(src) && bad === src;
  useEffect(() => (failed ? waitForImage(src!, () => setBad(null)) : undefined), [failed, src]);
  return { ok: Boolean(src) && !failed, onError: () => setBad(src ?? null) };
}

export default function NetImg({ src, fallback = null, ...rest }: Omit<ImgHTMLAttributes<HTMLImageElement>, 'src' | 'onError'> & { src: string | null | undefined; fallback?: ReactNode }) {
  const { ok, onError } = useNetImage(src);
  return ok ? <img {...rest} src={src!} onError={onError} /> : <>{fallback}</>;
}
