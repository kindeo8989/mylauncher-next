// 모드팩 소개 위쪽의 소셜 아이콘 줄: 소개 글(과 Modrinth가 준 링크)에 적힌 디스코드·패트리온·트위치 등의 주소를 아이콘으로 모은다.
// 눌렀을 때는 소개 글의 링크와 같은 길(openWebLink)로 열어서, 처음 보는 사이트는 한 번 묻는다.
import { useMemo } from 'react';
import { SOCIAL_PATHS } from '../../components/socialIconPaths';
import { hrefsOf, openWebLink } from '../../lib/richText';
import { socialLinks } from '../../lib/socialLinks';

export default function SocialRow({ body, format, links }: { body: string; format: 'md' | 'html'; links?: { url: string }[] }) {
  const items = useMemo(() => socialLinks([...(links ?? []).map((l) => l.url), ...hrefsOf(body, format)]), [body, format, links]);
  if (!items.length) return null;
  return (
    <div className="pd-social" role="list" aria-label="바로가기">
      {items.map((s) => (
        <button key={s.kind} type="button" role="listitem" className="pd-social-btn" title={`${s.label} (${new URL(s.url).host})`} aria-label={s.label} onClick={() => void openWebLink(s.url)}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path fill="currentColor" d={SOCIAL_PATHS[s.kind]} />
          </svg>
        </button>
      ))}
    </div>
  );
}
