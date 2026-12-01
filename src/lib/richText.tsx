// 인터넷에서 온 글(모드팩 소개·바뀐 점)을 안전하게 그린다.
// HTML을 그대로 넣지 않는다: 실행되지 않는 문서(DOMParser)로 읽은 뒤, 허용한 태그만 React 요소로 다시 만든다.
// 속성은 링크 주소·사진 주소·가운데 정렬만 쓰고, 스크립트·스타일·이벤트·프레임은 버린다. 사진은 정해진 서버(tauri.conf의 img-src)만.
import { createElement, useMemo, useState, type ReactNode } from 'react';
import { invoke } from './tauri';
import { markdownToHtml } from './markdown';

const ALLOWED = new Set(['p', 'br', 'hr', 'strong', 'b', 'em', 'i', 'u', 'del', 's', 'ul', 'ol', 'li', 'blockquote', 'code', 'pre', 'table', 'thead', 'tbody', 'tr', 'th', 'td', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'div', 'span', 'center', 'details', 'summary', 'sub', 'sup']);
const DROP = new Set(['script', 'style', 'iframe', 'object', 'embed', 'form', 'input', 'button', 'textarea', 'select', 'svg', 'math', 'video', 'audio', 'link', 'meta', 'base', 'title', 'head', 'noscript', 'template']);
// tauri.conf.json의 img-src와 같은 목록
const IMAGE_HOSTS = new Set(['cdn.modrinth.com', 'media.forgecdn.net', 'cdn.feed-the-beast.com', 'i.imgur.com', 'raw.githubusercontent.com', 'user-images.githubusercontent.com', 'i.ibb.co', 'wsrv.nl', 'i.postimg.cc', 'img.shields.io', 'cdn.jsdelivr.net', 'bisecthosting.com', 'www.bisecthosting.com', 'launchercontent.mojang.com']);
// Rust packs_open_link가 열어 주는 곳
const LINK_HOSTS = new Set(['www.curseforge.com', 'legacy.curseforge.com', 'modrinth.com', 'github.com']);
const MAX_NODES = 6000;

function parse(raw: string | null, base?: string): URL | null {
  try {
    const u = new URL(raw ?? '', base);
    return u.protocol === 'https:' && !u.username && !u.port ? u : null;
  } catch {
    return null;
  }
}

function imageUrl(raw: string | null): string | null {
  let u = parse(raw);
  if (!u) return null;
  if (u.hostname === 'imgur.com' && /^\/\w+\.(png|jpe?g|gif|webp)$/i.test(u.pathname)) u = new URL(`https://i.imgur.com${u.pathname}`);
  // GitHub의 파일 화면 주소는 그림 주소로 바꾼다
  const blob = u.hostname === 'github.com' && /^\/([^/]+)\/([^/]+)\/(?:blob|raw)\/(.+)$/.exec(u.pathname);
  if (blob) u = new URL(`https://raw.githubusercontent.com/${blob[1]}/${blob[2]}/${blob[3]}`);
  return IMAGE_HOSTS.has(u.hostname) ? u.href : null;
}

// 글자도 보여 줄 사진도 없는 덩어리 (만든 사람이 띄어 놓은 빈 줄이나, 허용하지 않은 사진만 든 것). 빈 자리를 남기지 않는다
const COLLAPSE = new Set(['p', 'div', 'center', 'span', 'a', 'b', 'i', 'em', 'strong', 'blockquote', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6']);
const isBlank = (el: Element) => !el.textContent?.trim() && !el.querySelector('hr') && !Array.from(el.querySelectorAll('img')).some((i) => imageUrl(i.getAttribute('src') ?? i.getAttribute('data-src')));
const before = (n: Node | null): Node | null => {
  let p = n?.previousSibling ?? null;
  while (p && p.nodeType === Node.TEXT_NODE && !p.textContent?.trim()) p = p.previousSibling;
  return p;
};
const isBr = (n: Node | null) => n instanceof Element && n.tagName === 'BR';

// CurseForge는 바깥 링크를 /linkout?remoteUrl=…로 감싼다
function linkUrl(raw: string | null): URL | null {
  const u = parse(raw, 'https://www.curseforge.com');
  const inner = u && u.pathname === '/linkout' ? u.searchParams.get('remoteUrl') : null;
  if (!inner) return u;
  return parse(inner) ?? parse(decodeURIComponent(inner));
}

// 못 불러온 사진은 자리를 남기지 않는다
function Picture({ src, alt, width }: { src: string; alt: string; width?: number }) {
  const [bad, setBad] = useState(false);
  if (bad) return null;
  return <img src={src} alt={alt} width={width} loading="lazy" referrerPolicy="no-referrer" draggable={false} onError={() => setBad(true)} />;
}

function Link({ url, children }: { url: URL; children: ReactNode }) {
  // 정해진 곳만 열 수 있다. 다른 곳은 주소를 보여 주기만 한다 (광고·가짜 사이트로 바로 가지 않게)
  if (!LINK_HOSTS.has(url.hostname))
    return (
      <span className="rt-link" title={url.href}>
        {children}
      </span>
    );
  return (
    <a
      href={url.href}
      title={url.href}
      onClick={(e) => {
        e.preventDefault();
        invoke('packs_open_link', { url: url.href });
      }}
      onAuxClick={(e) => e.preventDefault()}
    >
      {children}
    </a>
  );
}

function build(html: string): ReactNode {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  let left = MAX_NODES;
  const walk = (node: Node, key: number): ReactNode => {
    if (left-- <= 0) return null;
    if (node.nodeType === Node.TEXT_NODE) return node.textContent;
    if (!(node instanceof Element)) return null;
    const tag = node.tagName.toLowerCase();
    if (DROP.has(tag)) return null;
    if (COLLAPSE.has(tag) && isBlank(node)) return null;
    if (tag === 'br' && isBr(before(node)) && isBr(before(before(node)))) return null; // 빈 줄은 둘까지만
    const kids = () => Array.from(node.childNodes, (c, i) => walk(c, i));
    if (tag === 'img') {
      const src = imageUrl(node.getAttribute('src') ?? node.getAttribute('data-src'));
      const w = Number(/^\d+/.exec(node.getAttribute('width') ?? '')?.[0]);
      return src ? <Picture key={key} src={src} alt={node.getAttribute('alt') ?? ''} width={w >= 16 && w <= 2000 ? w : undefined} /> : null;
    }
    if (tag === 'a') {
      const url = linkUrl(node.getAttribute('href'));
      return url ? (
        <Link key={key} url={url}>
          {kids()}
        </Link>
      ) : (
        <span key={key}>{kids()}</span>
      );
    }
    if (tag === 'br' || tag === 'hr') return createElement(tag, { key });
    if (!ALLOWED.has(tag)) return <span key={key}>{kids()}</span>;
    const center = tag === 'center' || node.getAttribute('align') === 'center' || /text-align:\s*center/i.test(node.getAttribute('style') ?? '');
    return createElement(tag === 'center' ? 'div' : tag, { key, className: center ? 'rt-center' : undefined }, ...kids());
  };
  return Array.from(doc.body.childNodes, (c, i) => walk(c, i));
}

export default function RichText({ text, format }: { text: string; format: 'md' | 'html' }) {
  const content = useMemo(() => build(format === 'md' ? markdownToHtml(text) : text), [text, format]);
  return <div className="rt">{content}</div>;
}
