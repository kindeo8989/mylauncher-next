// 인스턴스의 작은 그림 (홈의 선반·인스턴스 목록)
import { useArt } from '../lib/photos';
import type { Instance } from '../pages/instances/types';

export default function InstArt({ inst }: { inst: Instance }) {
  return <img src={useArt(inst)} alt="" loading="lazy" draggable={false} />;
}
