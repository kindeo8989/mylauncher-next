// 새 서버 창: 이름 · 종류(바닐라·Forge·NeoForge·Fabric·Quilt) · 게임 버전 · 로더 버전 · 포트. EULA는 여기서 묻지 않고 처음 [시작]할 때 따로 묻는다.
import { useEffect, useState } from 'react';
import RamSlider, { type RamRange } from '../../components/RamSlider';
import { invoke } from '../../lib/tauri';
import { loaderLabel } from '../instances/types';
import { useDialog } from '../instances/parts';
import { VersionFields, useVersionPicker } from '../instances/VersionPicker';
import { SERVER_LOADERS, type ListReply, type Summary } from './types';

interface PortReply {
  ok: boolean;
  port: number;
  taken: number[];
}

export default function CreateServerDialog({ open, onClose, onCreated }: { open: boolean; onClose: () => void; onCreated: (id: string) => void }) {
  const ref = useDialog(open);
  const p = useVersionPicker(open);
  const [name, setName] = useState('');
  const [port, setPort] = useState('25565');
  const [taken, setTaken] = useState<number[]>([]);
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  const [range, setRange] = useState<RamRange | null>(null);
  const [ram, setRam] = useState(2048);

  // 열 때마다 비어 있는 포트와 메모리 범위를 받는다
  useEffect(() => {
    if (!open) return;
    setMsg('');
    invoke<Summary>('server_running_summary').then(
      (r) => {
        setRange({ totalRam: r.totalRam, ramStep: r.ramStep, floor: r.ramFloor, ceiling: r.ramCeiling, recommendedRam: 4096 });
        setRam((cur) => Math.min(Math.max(cur, r.ramFloor), r.ramCeiling));
      },
      () => {},
    );
    invoke<PortReply>('server_suggest_port').then(
      (r) => {
        setPort(String(r.port));
        setTaken(r.taken);
      },
      () => {},
    );
  }, [open]);

  // 지원하지 않는 로더가 골라져 있으면 바닐라로 (처음 값은 바닐라지만 방어)
  useEffect(() => {
    if (!SERVER_LOADERS.includes(p.loader)) p.setLoader('vanilla');
  }, [p.loader, p.setLoader]);

  const portNum = Number(port);
  const portBad = !Number.isInteger(portNum) || portNum < 1024 || portNum > 65535;
  const portUsed = !portBad && taken.includes(portNum);
  const autoName = p.mc ? `${p.loader === 'vanilla' ? '바닐라' : loaderLabel(p.loader)} ${p.mc} 서버` : '';
  const ready = p.complete && !portBad && !portUsed && !busy;
  const status = msg || (portBad ? '포트는 1024~65535 사이로 적어 주세요.' : portUsed ? `포트 ${portNum}은(는) 다른 서버가 쓰고 있어요.` : p.status);

  const create = async () => {
    setBusy(true);
    setMsg('');
    try {
      const r = await invoke<ListReply>('server_create', { name: name.trim() || autoName, mcVersion: p.mc, loader: p.loader, loaderVersion: p.loader === 'vanilla' ? '' : p.lv, port: portNum });
      if (!r.ok || !r.created) return setMsg(r.error ?? '만들지 못했어요.');
      // 만들고 바로 서버 파일 받기를 시작한다
      await invoke('server_update', { id: r.created, changes: { maxRam: ram, minRam: Math.min(ram, 1024) } });
      const i = await invoke<{ ok: boolean; error?: string }>('server_install', { id: r.created });
      setName('');
      onCreated(r.created);
      onClose();
      if (!i.ok) setMsg(i.error ?? '');
    } catch (e) {
      setMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog" aria-labelledby="sv-create-title" onClose={onClose}>
      <div className="notice-dialog-body">
        <h2 id="sv-create-title">새 서버</h2>
        <div className="inst-form">
          <label className="inst-field inst-span">
            <span>이름</span>
            <input className="text-input" value={name} maxLength={60} placeholder={autoName || '예: 친구들과 서버'} onChange={(e) => setName(e.target.value)} />
          </label>
          <VersionFields p={p} loaders={SERVER_LOADERS} />
          <label className="inst-field inst-span">
            <span>포트</span>
            <input className={`text-input sv-port${portBad || portUsed ? ' bad' : ''}`} inputMode="numeric" value={port} maxLength={5} aria-invalid={portBad || portUsed} onChange={(e) => setPort(e.target.value.replace(/\D/g, ''))} />
          </label>
          <div className="inst-field inst-span">
            <span>메모리 (최대 {Math.round((ram / 1024) * 10) / 10}GB)</span>
            <RamSlider range={range} value={ram} onInput={setRam} label="서버 최대 메모리" />
          </div>
        </div>
        <p className="versions foot-note">Forge·NeoForge·Quilt 서버는 아직 만들 수 없어요.</p>
        <div className="logout-foot">
          <p className={`versions foot-note${portBad || portUsed ? ' bad' : ''}`} role="status">
            {status}
          </p>
          <button className="secondary-button" type="button" onClick={onClose}>
            취소
          </button>
          <button className="outline-button inst-primary" type="button" disabled={!ready} onClick={create}>
            만들기
          </button>
        </div>
      </div>
    </dialog>
  );
}
