// 표의 그림 칸 (모드·팩·월드). 그림이 없거나 못 불러오면 글꼴 아이콘
import { useState } from 'react';
import { GLYPH, Icon } from '../mods/helpers';

export function ItemIcon({ icon, glyph }: { icon: string | null; glyph?: string }) {
  const [bad, setBad] = useState(''); // 못 불러온 그림 (인터넷이 끊겼을 때)
  const ok = icon !== null && icon !== bad;
  return <span className={`cv-icon${ok ? ' has-img' : ''}`}>{ok ? <img src={icon} alt="" loading="lazy" draggable={false} onError={() => setBad(icon)} /> : <Icon glyph={glyph ?? GLYPH.box} />}</span>;
}
