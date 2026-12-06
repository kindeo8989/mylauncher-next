// 설정 화면의 작은 부품 (인스턴스 화면의 ServerPanel도 쓴다)
import { Switch as ToggleSwitch } from '../../components/Switch';

// 켜고 끄는 스위치 (누르는 즉시 onChange)
export function Switch({ id, label, checked, onChange, disabled }: { id: string; label: string; checked: boolean; onChange: (value: boolean) => void; disabled?: boolean }) {
  return <ToggleSwitch id={id} label={label} checked={checked} onChange={onChange} disabled={disabled} />;
}
