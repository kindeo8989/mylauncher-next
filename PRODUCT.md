# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(Windows desktop app built with Tauri 2: the UI is React + TypeScript in a WebView2 window with a custom title bar. Design language is web, not native Windows.)

## Users

A small, closed group: the owner, friends and members of the owner's Minecraft RPG server. Korean speakers. Not a public product; there is no anonymous audience to win over.

Typical situation: someone wants to get into the RPG server tonight and play, without thinking about mod versions. Some also use it to try other Minecraft versions and modpacks.

## Product Purpose

A Minecraft launcher (MyLauncher 2.x, the next version of MyLauncher-Web, delivered to existing users as an update) that runs multiple Minecraft versions, mod loaders and modpacks, like Prism Launcher or the CurseForge app, built on top of the earlier MyLauncher-Web (1.20.1 + Forge only).

Success: a member opens the launcher, presses Play, and is in the RPG server with the right mods, with no manual setup. Everything else (other instances, modpacks) works without getting in the way of that.

## Positioning

Getting into the RPG server is easy. The default `rpg-server` instance (1.20.1 + Forge 47.4.26) syncs its mods from the server's mod list automatically. It is optional: new installs do not get it unless they add it (empty-home card or New Instance), and deleting it sends it to the trash and it does not come back by itself. Prism or CurseForge cannot offer that for this server.

## Operating Context

- Windows PC, launched before a play session; used briefly, then the game takes over.
- Home screen: server status, news and patch notes, account, Play button, over a photo background.
- Instances screen: create instances (vanilla, Forge, NeoForge, Fabric, Quilt), install modpacks from Modrinth, CurseForge and FTB, or import files.
- There is no left sidebar: navigation is the top menu bar, which doubles as the title bar. Every instance's mods, packs, worlds, screenshots and settings, the RPG server instance's included, live in that instance's Manage view; cards and Manage have their own Play button.
- Microsoft account login, crash guidance and problem reports, signed self-updates.

## Capabilities and Constraints

- Feature list: `docs/launcher-features.md`. Development rules: `CLAUDE.md`.
- Style rules from CLAUDE.md:
  - colors come only from `src/styles/theme.css` variables;
  - font weight is 600 or lower;
  - spacing uses a 4px grid (2px allowed);
  - font sizes are only 12/13/14/16/20/24/32/34;
  - glass (translucent + blur) is used only on the home screen, over the photo.
- Screen logic lives in `src/lib/` (the play flow is `src/lib/play/playFlow.ts`) and the screens in `src/pages/`; there is no `src/legacy`.
- Title bar (the top menu bar) height is 44 in both `theme.css --titlebar-height` and `main.rs TITLEBAR_HEIGHT`.
- Progress-step labels appear in both Rust and `src/lib/play/playFlow.ts`.

## Brand Commitments

- Keep the home screen's photo background.
- Name: MyLauncher (internal product name MyLauncher-Web).
- The visual style is open to change. The owner will try a new look and revert it if it feels too different or wrong, so changes should be easy to roll back (uncommitted or in separate commits).

## Evidence on Hand

- Home background photos and app icon: `public/images/`, `app-icon-src.png`.
- Real copy lives in the screens themselves (Korean).
- There are no testimonials, user counts or public marketing claims. Do not invent any.

## Product Principles

1. The path to the RPG server comes first: Play is always obvious, and nothing else competes with it on the home screen.
2. Speak plainly in Korean to people who are not technical; explain problems in words and actions, not codes.
3. Multi-version and modpack features are there when needed and stay out of the way when not.
4. Safety is quiet but real: verified downloads and recoverable deletes (trash), never alarming.
