// 서버 화면: 왼쪽 서버 목록(켜진 서버가 맨 위, 맨 아래 [+ 새 서버]), 오른쪽은 고른 서버의 칸들(ServerPane).
// 내 PC에 마인크래프트 서버를 만들고 켜고 끈다. 계획은 docs/server-host-plan.md. 틀은 인스턴스 화면과 같은 모양을 쓴다.
import { useCallback, useEffect, useState } from "react";
import { useApp } from "../app/AppContext";
import { G, Ico } from "../components/Ico";
import { reloadServers, useServers } from "../lib/play/serverStore";
import { requestStart } from "../lib/play/serverFlow";
import { byName } from "../lib/order";
import { invoke } from "../lib/tauri";
import { showToast } from "../lib/toast";
import { nameLines, useMultiPick } from "../lib/useMultiPick";
import { loaderLabel } from "./instances/types";
import { AskDialog, type Ask } from "./instances/parts";
import CreateServerDialog from "./servers/CreateServerDialog";
import { EulaDialog, MultiRunDialog } from "./servers/ServerDialogs";
import { usePageBack } from "./find/list";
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
      byName(a.name, b.name),
  );

export default function ServersPage({ active }: { active: boolean }) {
  const { registerRefresh, showPage } = useApp();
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
  // 숨겨 둔 기능이라 만든 서버가 없으면 이 화면도 없다: 마지막 서버를 지우면 홈으로 (serverStore serversShown)
  const gone = active && loaded && list.length === 0;
  useEffect(() => {
    if (gone) showPage("home");
  }, [gone, showPage]);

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

  // 여러 개 골라 지우기: 켜져 있거나 받는 중인 서버는 고를 수 없다 (Rust server_delete도 거부한다)
  const canPick = (s: Server) =>
    s.state === "stopped" && !s.installing && !installs[s.id];
  const pick = useMultiPick(shown.filter(canPick).map((s) => s.id));

  const removeMany = async () => {
    const targets = shown.filter((s) => pick.ids.includes(s.id));
    if (!targets.length) return;
    const ok = await askUser({
      title: `서버 ${targets.length}개를 지울까요?`,
      text: `${nameLines(targets.map((s) => s.name))}\n\n서버 폴더를 월드·모드와 함께 휴지통으로 보내요. 필요하면 휴지통에서 되돌릴 수 있어요.`,
      okLabel: "휴지통으로 보내기",
      danger: true,
    });
    if (ok === null) return;
    // 하나씩 차례로 지운다(검사는 server_delete 한 곳에서). 목록은 끝나고 한 번만 새로 불러온다
    const failed: string[] = [];
    let firstError = "";
    for (const s of targets) {
      try {
        const r = await invoke<ListReply>("server_delete", { id: s.id });
        if (!r.ok) {
          failed.push(s.name);
          firstError ||= r.error ?? "";
        }
      } catch {
        failed.push(s.name);
      }
    }
    await reloadServers();
    pick.stop();
    if (targets.some((s) => s.id === viewId)) setViewId("");
    if (failed.length)
      showToast(
        `${targets.length}개 중 ${failed.length}개는 지우지 못했어요: ${failed.join(", ")}${firstError ? ` (${firstError})` : ""}`,
        true,
      );
    else showToast(`서버 ${targets.length}개를 휴지통으로 보냈어요.`);
  };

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
  usePageBack(pick.picking && !inMarket, "servers", () => pick.stop()); // 여러 개 고르는 중의 Esc·뒤로는 고르기만 끝낸다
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
            {pick.picking ? (
              <>
                <h2 className="sv-list-title">{pick.ids.length}개 선택</h2>
                <div className="mp-tools">
                  <button
                    type="button"
                    className="mp-btn"
                    onClick={pick.toggleAll}
                  >
                    {pick.all ? "선택 해제" : "전체 선택"}
                  </button>
                  <button type="button" className="mp-btn" onClick={pick.stop}>
                    취소
                  </button>
                </div>
              </>
            ) : (
              <>
                <h2 className="sv-list-title">내 서버</h2>
                <div className="mp-tools">
                  {shown.length > 0 && (
                    <button type="button" className="mp-btn" onClick={pick.start}>
                      선택
                    </button>
                  )}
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
              </>
            )}
          </div>
          <div className="ip-scroll">
            {shown.map((s) => {
              const on = !pick.picking && server?.id === s.id;
              const p = installs[s.id];
              const can = canPick(s);
              const checked = pick.has(s.id) && can;
              return (
                <div
                  key={s.id}
                  className={`ip-row${on ? " on" : ""}${checked ? " picked" : ""}`}
                >
                  <button
                    type="button"
                    className="ip-name"
                    aria-current={on ? "true" : undefined}
                    role={pick.picking ? "checkbox" : undefined}
                    aria-checked={pick.picking ? checked : undefined}
                    disabled={pick.picking && !can}
                    title={
                      pick.picking && !can
                        ? "켜져 있거나 받는 중인 서버는 고를 수 없어요"
                        : undefined
                    }
                    onClick={() =>
                      pick.picking ? pick.toggle(s.id) : setViewId(s.id)
                    }
                  >
                    {pick.picking && (
                      <span
                        className={`mp-box${checked ? " on" : ""}`}
                        aria-hidden="true"
                      >
                        {checked && <Ico g={G.check} />}
                      </span>
                    )}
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
                  {!pick.picking && s.state === "stopped" && !s.installing && !p && (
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
          {pick.picking ? (
            <button
              type="button"
              className="sv-add mp-del"
              disabled={!pick.ids.length}
              onClick={removeMany}
            >
              {pick.ids.length ? `${pick.ids.length}개 지우기` : "지울 서버를 골라 주세요"}
            </button>
          ) : (
            <button
              type="button"
              className="sv-add"
              onClick={() => setCreating(true)}
            >
              <Ico g={G.plus} />새 서버
            </button>
          )}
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
