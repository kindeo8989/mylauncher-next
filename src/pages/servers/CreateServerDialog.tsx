// 새 서버 창: 이름 · 종류(바닐라·Forge·NeoForge·Fabric·Quilt·Paper·Purpur·Folia) · 게임 버전 · 로더 버전 · 포트. EULA는 여기서 묻지 않고 처음 [시작]할 때 따로 묻는다.
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { invoke } from '../../lib/tauri';
import { showToast } from '../../lib/toast';
import { isPluginLoader, loaderLabel } from '../instances/types';
import { useDialog } from '../instances/parts';
import { VersionFields, useVersionPicker } from '../instances/VersionPicker';
import { SERVER_LOADERS, type ListReply } from './types';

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
  const making = useRef(false); // 두 번 만들기 방지

  // 다시 여는 순간에 새 창으로 만든다 (닫히는 동안에는 보이던 것을 그대로 둔다)
  const [wasOpen, setWasOpen] = useState(open);
  const [portOpen, setPortOpen] = useState(false);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setName('');
      setPortOpen(false);
      p.reset();
    }
  }

  // 열 때마다 비어 있는 포트를 받는다
  useEffect(() => {
    if (!open) return;
    setMsg('');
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
  // 포트가 잘못되면 칸을 펼쳐 둔다. 고치는 동안 접히지 않게 다시 접는 것은 사용자만 한다
  useEffect(() => {
    if (portBad || portUsed) setPortOpen(true);
  }, [portBad, portUsed]);
  const status = msg || (portBad ? '포트는 1024~65535 사이로 적어 주세요.' : portUsed ? `포트 ${portNum}은(는) 다른 서버가 쓰고 있어요.` : p.status);

  const create = async () => {
    if (making.current) return;
    making.current = true;
    setBusy(true);
    setMsg('');
    try {
      const r = await invoke<ListReply>('server_create', { name: name.trim() || autoName, mcVersion: p.mc, loader: p.loader, loaderVersion: p.loader === 'vanilla' ? '' : p.lv, port: portNum });
      if (!r.ok || !r.created) return setMsg(r.error ?? '만들지 못했어요.');
      // 만들고 바로 서버 파일 받기를 시작한다
      const i = await invoke<{ ok: boolean; error?: string }>('server_install', { id: r.created });
      setName('');
      onCreated(r.created);
      onClose();
      // 창은 이미 닫혔으니 이유는 알림(토스트)으로 보인다 (서버는 만들어졌고 [받기]를 다시 누르면 된다)
      if (!i.ok) showToast(i.error ?? '서버는 만들었지만 서버 파일 받기를 시작하지 못했어요. 서버 화면에서 다시 시도해 주세요.', true);
    } catch (e) {
      setMsg(String(e));
    } finally {
      making.current = false;
      setBusy(false);
    }
  };

  // 이름 칸에서 Enter로도 만든다. 버전 찾기 칸의 Enter는 만들지 않는다
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (ready) void create();
  };

  return (
    <dialog ref={ref} className="notice-dialog inst-dialog" aria-labelledby="sv-create-title" onClose={onClose}>
      <form className="notice-dialog-body" onSubmit={submit} onKeyDown={(e) => e.key === 'Enter' && e.target instanceof HTMLInputElement && e.target.type === 'search' && e.preventDefault()}>
        <h2 id="sv-create-title">새 서버</h2>
        <div className="inst-form">
          <label className="inst-field inst-span">
            <span>이름</span>
            <input className="text-input" value={name} maxLength={60} placeholder={autoName || '예: 친구들과 서버'} onChange={(e) => setName(e.target.value)} />
          </label>
          <VersionFields p={p} loaders={SERVER_LOADERS} />
          {isPluginLoader(p.loader) && (
            <p className="versions inst-span sv-note">
              {p.loader === 'folia'
                ? '모드 없는 일반 클라이언트로 접속해요. Folia는 멀티스레드 서버라서 Folia를 지원한다고 적힌 플러그인만 쓸 수 있어요.'
                : p.loader === 'spigot' || p.loader === 'craftbukkit'
                ? '서버 파일을 이 PC에서 직접 만들어요. 처음엔 5~15분 걸리고 디스크 3GB쯤 필요해요. 한 번 만든 버전은 다음 서버에서 바로 써요.'
                : '모드 없는 일반 클라이언트로 접속해요. 기능은 모드 대신 플러그인(plugins 폴더)으로 더해요.'}
            </p>
          )}
          <details className="sv-fold inst-span" open={portOpen} onToggle={(e) => {
              setPortOpen(e.currentTarget.open);
              if (e.currentTarget.open) e.currentTarget.scrollIntoView({ block: 'end' }); // 펼친 칸이 창 아래에 가려지지 않게
            }}>
            <summary>고급: 포트</summary>
            <label className="inst-field">
              <span>포트 (친구가 접속할 때 쓰는 번호예요. 잘 모르면 그대로 두세요)</span>
              <input className={`text-input sv-port${portBad || portUsed ? ' bad' : ''}`} inputMode="numeric" value={port} maxLength={5} aria-invalid={portBad || portUsed} onChange={(e) => setPort(e.target.value.replace(/\D/g, ''))} />
            </label>
          </details>
        </div>
        <div className="logout-foot">
          <p className={`versions foot-note${portBad || portUsed ? ' bad' : ''}`} role="status">
            {status}
          </p>
          <button className="secondary-button" type="button" onClick={onClose}>
            취소
          </button>
          <button className="outline-button inst-primary" type="submit" disabled={!ready}>
            만들기
          </button>
        </div>
      </form>
    </dialog>
  );
}
