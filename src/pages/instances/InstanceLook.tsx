// 인스턴스 설정 › 정보: 이 인스턴스만의 화면 분위기(포인트 색·밝기). 없으면 전체 설정(설정 › 화면)을 따른다.
// 저장은 Rust(instance_set_look → instance.json의 look). 고른 인스턴스가 바뀌면 화면(lookSync)이 알아서 덮어쓴다.
import { useEffect, useRef, useState } from 'react';
import { Dropdown } from '../../components/Dropdown';
import { reloadInstances, useInstances } from '../../lib/instances/instancesStore';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { OwnDot } from './settingsParts';
import type { Instance, InstanceLook, LookPalette } from './types';

const PALETTE_OPTIONS: { value: '' | LookPalette; label: string }[] = [
  { value: '', label: '전체 설정 따르기' },
  { value: 'torch', label: '횃불' },
  { value: 'forest', label: '숲' },
  { value: 'gold', label: '금색' },
  { value: 'overworld', label: '오버월드' },
  { value: 'nether', label: '네더' },
  { value: 'end', label: '엔드' },
  { value: 'fromBg', label: '배경에서 뽑기' },
  { value: 'fromSkin', label: '내 스킨에서 뽑기' },
  { value: 'custom', label: '직접 고르기' },
];
const THEME_OPTIONS: { value: '' | 'light' | 'dark'; label: string }[] = [
  { value: '', label: '전체 설정 따르기' },
  { value: 'light', label: '밝게' },
  { value: 'dark', label: '어둡게' },
];
const CUSTOM_DEFAULT = '#e08a3c';

export default function InstanceLookRows({ inst }: { inst: Instance }) {
  const saved: InstanceLook = useInstances().list.find((i) => i.id === inst.id)?.look ?? {};
  const [color, setColor] = useState(saved.custom ?? CUSTOM_DEFAULT);
  const picker = useRef<HTMLInputElement>(null);

  const save = async (next: InstanceLook) => {
    const clean: InstanceLook = {};
    if (next.palette) clean.palette = next.palette;
    if (next.palette === 'custom') clean.custom = next.custom ?? color;
    if (next.theme) clean.theme = next.theme;
    const empty = !clean.palette && !clean.theme;
    const r = await invoke<{ ok: boolean; error?: string }>('instance_set_look', { id: inst.id, look: empty ? null : clean }).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) return showToast(r.error ?? '저장하지 못했어요.', true);
    await reloadInstances();
  };

  // 색 고르개를 닫을 때(change) 한 번만 저장한다. 고르는 동안은 화면에만 바로 보여 준다
  const savedRef = useRef(saved);
  savedRef.current = saved;
  useEffect(() => {
    const el = picker.current;
    if (!el) return;
    const done = () => void save({ ...savedRef.current, palette: 'custom', custom: el.value });
    el.addEventListener('change', done);
    return () => el.removeEventListener('change', done);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- save는 매번 새로 만들어지지만 값은 savedRef로 읽는다
  }, [saved.palette]);

  const ownPalette = saved.palette ?? '';
  const ownTheme = saved.theme ?? '';
  return (
    <>
      <span className="is-k">화면 색{ownPalette && <OwnDot />}</span>
      <span className="is-v">
        <Dropdown value={ownPalette} ariaLabel="이 인스턴스의 포인트 색" className="is-pick" field={false} fit options={PALETTE_OPTIONS} onChange={(v) => void save({ ...saved, palette: (v || undefined) as LookPalette | undefined, custom: saved.custom ?? color })} />
        {ownPalette === 'custom' && (
          <input
            ref={picker}
            type="color"
            className="is-color"
            aria-label="이 인스턴스의 포인트 색 직접 고르기"
            value={color}
            onChange={(e) => {
              setColor(e.target.value);
              window.launcherLook.setLayer('instance', { ...saved, palette: 'custom', custom: e.target.value }); // 고르는 동안 미리 보기
            }}
          />
        )}
      </span>
      <span className="is-a">
        {ownPalette && (
          <button type="button" className="outline-button" onClick={() => void save({ ...saved, palette: undefined, custom: undefined })}>
            되돌리기
          </button>
        )}
      </span>

      <span className="is-k">화면 밝기{ownTheme && <OwnDot />}</span>
      <span className="is-v">
        <Dropdown value={ownTheme} ariaLabel="이 인스턴스의 밝기" className="is-pick" field={false} fit options={THEME_OPTIONS} onChange={(v) => void save({ ...saved, theme: (v || undefined) as 'light' | 'dark' | undefined })} />
      </span>
      <span className="is-a">
        {ownTheme && (
          <button type="button" className="outline-button" onClick={() => void save({ ...saved, theme: undefined })}>
            되돌리기
          </button>
        )}
      </span>
    </>
  );
}
