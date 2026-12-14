// 소개 글에 들어 있는 디스코드 서버 위젯 사진(예: 접속자 수 카드)만 허용한다. 디스코드의 다른 사진 주소는 막는다.
// 서버는 tauri.conf.json의 img-src와 같다.
const HOSTS = new Set(['discord.com', 'discordapp.com']);
const WIDGET_PATH = /^\/api\/guilds\/\d{5,25}\/widget\.png$/;

export const isDiscordHost = (host: string) => HOSTS.has(host);
export const isDiscordWidget = (u: URL) => HOSTS.has(u.hostname) && WIDGET_PATH.test(u.pathname);
