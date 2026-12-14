// 서버 화면: 왼쪽 서버 목록(켜진 서버가 맨 위, 맨 아래 [+ 새 서버]), 오른쪽은 고른 서버의 칸들(ServerPane).
// 내 PC에 마인크래프트 서버를 만들고 켜고 끈다. 계획은 docs/server-host-plan.md. 틀은 인스턴스 화면과 같은 모양을 쓴다.
import { useCallback, useEffect, useState } from "react";
import { useApp } from "../app/AppContext";
import { G, Ico } from "../components/Ico";
import { reloadServers, useServers } from "../lib/play/serverStore";
import { requestStart } from "../lib/play/serverFlow";
import { invoke } from "../lib/tauri";
import { showToast } from "../lib/toast";
import { loaderLabel } from "./instances/types";
import { AskDialog, type Ask } from "./instances/parts";
import CreateServerDialog from "./servers/CreateServerDialog";
import { EulaDialog, MultiRunDialog } from "./servers/ServerDialogs";
import ContentMarket from "./instances/tabs/ContentMarket";
import type { FindKind } from "./instances/content";
import { serverAsInstance } from "./servers/asInstance";
import ServerPane, { type ServerTab } from "./servers/ServerPane";
import {
  STATE_LABEL,
  type ListReply,
  type Reply,
  type Server,
} from "./servers/types";

const sortServers = (list: Server[]) =>
  [...list].sort(
    (a, b) =>
      Number(b.state !== "stopped") - Number(a.state !== "stopped") ||
      (b.lastStarted ?? "").localeCompare(a.lastStarted ?? "") ||
      a.name.localeCompare(b.name, "ko"),
  );

export default function ServersPage({ active }: { active: boolean }) {
  const { registerRefresh } = useApp();
  const { list, loaded, installs } = useServers();
  const [viewId, setViewId] = useState("");
  const [tab, setTab] = useState<ServerTab>("console");
  const [creating, setCreating] = useState(false);
  const [market, setMarket] = useState<{
    kind: FindKind;
    query: string;
  } | null>(null); // 받기 화면 (모드·데이터 팩·월드)
  const [ask, setAsk] = useState<Ask | null>(null);
  const askUser = (a: Omit<Ask, "resolve">) =>
    new Promise<string | null>((resolve) => setAsk({ ...a, resolve }));

  useEffect(() => registerRefresh("servers", reloadServers), [registerRefresh]);
  useEffect(() => {
    if (active) reloadServers();
  }, [active]);

  // 다른 곳에서 서버 화면을 열어 달라고 보낸다 (playFlow 같은 흐름: openServers)
  useEffect(() => {
    const onOpen = (e: Event) => {
      const d = (e as CustomEvent<{ id: string; tab: string }>).detail;
      setMarket(null);
      if (d.id) setViewId(d.id);
      if (
        d.tab === "console" ||
        d.tab === "rules" ||
        d.tab === "players" ||
        d.tab === "worlds" ||
        d.tab === "mods" ||
        d.tab === "settings"
      )
        setTab(d.tab);
    };
    window.addEventListener("mylauncher:servers", onOpen);
    return () => window.removeEventListener("mylauncher:servers", onOpen);
  }, []);

  const shown = sortServers(list);
  const server = shown.find((s) => s.id === viewId) ?? shown[0] ?? null;

  const rename = useCallback(async (s: Server) => {
    const v = await askUser({
      title: "서버 이름 바꾸기",
      text: "",
      okLabel: "바꾸기",
      input: s.name,
    });
    if (v === null) return;
    const r = await invoke<Reply>("server_rename", { id: s.id, name: v });
    if (!r.ok) showToast(r.error ?? "이름을 바꾸지 못했어요.", true);
    reloadServers();
  }, []);

  const remove = useCallback(async (s: Server) => {
    const ok = await askUser({
      title: `'${s.name}' 서버를 지울까요?`,
      text: "서버 폴더를 월드·모드와 함께 휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요.",
      okLabel: "휴지통으로 보내기",
      danger: true,
    });
    if (ok === null) return;
    const r = await invoke<ListReply>("server_delete", { id: s.id });
    if (!r.ok) return showToast(r.error ?? "지우지 못했어요.", true);
    setViewId("");
    reloadServers();
  }, []);

  const reinstall = useCallback(async (s: Server) => {
    const ok = await askUser({
      title: "서버 파일을 다시 받을까요?",
      text: "서버 파일(server.jar 등)만 다시 받아요. 월드와 설정은 그대로 둬요.",
      okLabel: "다시 받기",
    });
    if (ok === null) return;
    const r = await invoke<Reply>("server_reinstall", { id: s.id });
    if (!r.ok) showToast(r.error ?? "받지 못했어요.", true);
    reloadServers();
  }, []);

  const quickStart = async (s: Server) => {
    await requestStart(s);
    reloadServers();
  };

  // 받기 화면: 서버가 바뀌거나 사라지면 닫는다. 바닐라 서버는 모드를 못 넣으므로 데이터 팩부터.
  const marketKinds: FindKind[] =
    server && server.loader !== "vanilla"
      ? ["mods", "datapacks", "worlds"]
      : ["datapacks", "worlds"];
  const marketKind =
    market && marketKinds.includes(market.kind)
      ? market.kind
      : (marketKinds[0] ?? "datapacks");
  const inMarket = Boolean(market && server);
  const closeMarket = () => {
    setTab(marketKind === "mods" ? "mods" : "worlds");
    setMarket(null);
  };

  return (
    <>
      {market && server && (
        <ContentMarket
          key={`${server.id}:${marketKind}`}
          page="servers"
          inst={serverAsInstance(server)}
          kind={marketKind}
          kinds={marketKinds}
          active={active}
          startQuery={market.query}
          onKind={(k) => setMarket({ kind: k, query: "" })}
          onClose={closeMarket}
        />
      )}
      <section
        className="page ip sv"
        data-page="servers"
        hidden={!active || inMarket}
      >
        <aside className="ip-list" aria-label="서버 목록">
          <div className="ip-tools sv-tools-head">
            <h2 className="sv-list-title">내 서버</h2>
            <button
              type="button"
              className="ip-add"
              title="새 서버"
              aria-label="새 서버"
              onClick={() => setCreating(true)}
            >
              <Ico g={G.plus} />
            </button>
          </div>
          <div className="ip-scroll">
            {shown.map((s) => {
              const on = server?.id === s.id;
              const p = installs[s.id];
              return (
                <div key={s.id} className={`ip-row${on ? " on" : ""}`}>
                  <button
                    type="button"
                    className="ip-name"
                    aria-current={on ? "true" : undefined}
                    onClick={() => setViewId(s.id)}
                  >
                    <span className="sv-letter" aria-hidden="true">
                      {s.name.trim().charAt(0).toUpperCase()}
                    </span>
                    <span>
                      <strong title={s.name}>{s.name}</strong>
                      <small>
                        {s.installing || p
                          ? `받는 중${p?.percent != null ? ` · ${p.percent}%` : ""}`
                          : [
                              s.mcVersion,
                              s.loader === "vanilla"
                                ? ""
                                : loaderLabel(s.loader),
                              `:${s.port}`,
                            ]
                              .filter(Boolean)
                              .join(" · ")}
                      </small>
                    </span>
                    <span
                      className={`sv-dot ${s.state}`}
                      role="img"
                      aria-label={
                        STATE_LABEL[s.state] +
                        (s.state === "running" ? ` ${s.players.length}명` : "")
                      }
                      title={
                        STATE_LABEL[s.state] +
                        (s.state === "running"
                          ? ` · ${s.players.length}명`
                          : "")
                      }
                    ></span>
                  </button>
                  {s.state === "stopped" && !s.installing && !p && (
                    <button
                      type="button"
                      className="ip-play"
                      title="바로 시작"
                      aria-label={`${s.name} 바로 시작`}
                      onClick={() => quickStart(s)}
                    >
                      <Ico g={G.play} />
                    </button>
                  )}
                </div>
              );
            })}
            {loaded && !shown.length && (
              <p className="versions ip-none">아직 서버가 없어요.</p>
            )}
          </div>
          <button
            type="button"
            className="sv-add"
            onClick={() => setCreating(true)}
          >
            <Ico g={G.plus} />새 서버
          </button>
        </aside>
        <div className="ip-pane">
          {server ? (
            <ServerPane
              key={server.id}
              server={server}
              tab={tab}
              onTab={setTab}
              onRename={() => rename(server)}
              onRemove={() => remove(server)}
              onReinstall={() => reinstall(server)}
              onMarket={(kind, query) => setMarket({ kind, query })}
            />
          ) : (
            <div className="ip-empty">
              {loaded ? (
                <>
                  <span className="icon" aria-hidden="true">
                    {""}
                  </span>
                  <h1>내 서버를 열어 보세요</h1>
                  <p className="versions">
                    내 PC에 마인크래프트 서버를 만들고, 친구들과 같이 놀 수
                    있어요. 런처에서 켜고 끄고 콘솔까지 다룰 수 있어요.
                  </p>
                  <div className="inst-actions">
                    <button
                      type="button"
                      className="outline-button inst-primary"
                      onClick={() => setCreating(true)}
                    >
                      새 서버 만들기
                    </button>
                  </div>
                </>
              ) : (
                <p className="versions">서버를 불러오는 중…</p>
              )}
            </div>
          )}
        </div>
        <CreateServerDialog
          open={creating}
          onClose={() => setCreating(false)}
          onCreated={async (id) => {
            await reloadServers();
            setViewId(id);
            setTab("console");
          }}
        />
        <MultiRunDialog />
        <EulaDialog />
        <AskDialog ask={ask} onDone={() => setAsk(null)} />
      </section>
    </>
  );
}
