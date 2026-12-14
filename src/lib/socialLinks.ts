// 소개 글에 적힌 주소 중 알려진 소셜 사이트(디스코드·패트리온 등)만 골라 아이콘 줄로 보여 주기 위한 도우미.
// 호스트 이름이 정확히 같은 것만 인정한다(discord.com.evil.com 같은 가짜는 거부). https만, 주소에 계정·포트가 있으면 거부.

export type SocialKind = 'discord' | 'patreon' | 'kofi' | 'twitch' | 'youtube' | 'bluesky' | 'x' | 'reddit' | 'github';

export interface SocialLink {
  kind: SocialKind;
  label: string;
  url: string;
}

// 보여 주는 차례. 종류마다 하나만 보여 준다
const ORDER: SocialKind[] = ['discord', 'patreon', 'kofi', 'twitch', 'youtube', 'bluesky', 'x', 'reddit', 'github'];
export const LABEL: Record<SocialKind, string> = { discord: '디스코드', patreon: '패트리온', kofi: '코피', twitch: '트위치', youtube: '유튜브', bluesky: '블루스카이', x: 'X', reddit: '레딧', github: '깃허브' };

const www = (h: string) => h.replace(/^www\./, '');

function kindOf(u: URL): SocialKind | null {
  const host = www(u.hostname);
  const path = u.pathname;
  switch (host) {
    case 'discord.gg':
      return /^\/[\w-]{2,}$/.test(path) ? 'discord' : null;
    case 'discord.com':
    case 'discordapp.com':
      return /^\/invite\/[\w-]{2,}$/.test(path) ? 'discord' : null;
    case 'patreon.com':
      return /^\/(?:c\/[\w-]+|[\w-]{2,})\/?$/.test(path) ? 'patreon' : null;
    case 'ko-fi.com':
      return /^\/[\w-]{2,}$/.test(path) ? 'kofi' : null;
    case 'twitch.tv':
      return /^\/[\w]{2,}$/.test(path) ? 'twitch' : null;
    case 'youtube.com':
      return /^\/(?:@[\w.-]+|channel\/[\w-]+|c\/[\w.-]+|user\/[\w.-]+)\/?$/.test(path) ? 'youtube' : null; // 영상 하나가 아니라 채널만
    case 'bsky.app':
      return /^\/profile\/[\w.-]+$/.test(path) ? 'bluesky' : null;
    case 'x.com':
    case 'twitter.com':
      return /^\/\w{1,15}$/.test(path) ? 'x' : null;
    case 'reddit.com':
      return /^\/r\/\w{2,}\/?$/.test(path) ? 'reddit' : null;
    case 'github.com':
      return /^\/[\w.-]+(?:\/[\w.-]+)?\/?$/.test(path) ? 'github' : null; // 사용자 또는 저장소 첫 화면
    default:
      return null;
  }
}

// 주소 목록에서 소셜 링크만 골라 정해진 차례로 돌려준다 (종류마다 처음 나온 하나)
export function socialLinks(urls: string[]): SocialLink[] {
  const found = new Map<SocialKind, string>();
  for (const raw of urls) {
    let u: URL;
    try {
      u = new URL(raw);
    } catch {
      continue;
    }
    if (u.protocol !== 'https:' || u.username || u.password || u.port) continue;
    const kind = kindOf(u);
    if (kind && !found.has(kind)) found.set(kind, u.href);
  }
  return ORDER.filter((k) => found.has(k)).map((k) => ({ kind: k, label: LABEL[k], url: found.get(k)! }));
}
