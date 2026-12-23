// 표의 그림 칸 (모드·팩·월드). 그림이 없거나 못 불러오면 글꼴 아이콘
import { useNetImage } from '../../components/NetImg';
import { GLYPH, Icon } from '../mods/helpers';

export function ItemIcon({ icon, glyph }: { icon: string | null; glyph?: string }) {
  const { ok, onError } = useNetImage(icon);
  return <span className={`cv-icon${ok ? ' has-img' : ''}`}>{ok ? <img src={icon!} alt="" loading="lazy" draggable={false} onError={onError} /> : <Icon glyph={glyph ?? GLYPH.box} />}</span>;
}
