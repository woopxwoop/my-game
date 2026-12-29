# Bulletin Board Game — Design Notes

A self-hosted, gamified todo list: Canvas assignments are posted on a bulletin board, and finishing them earns rewards.

This doc separates what has been **decided** from **ideas** that are still open. Only move something into "Decided" after explicitly agreeing to it.

---

## Decided

### v1 scope (2026-11-29)

v1 is a mock-up to find out whether the core loop is fun. Left out of v1:

- **Materials, the hub and hub customization.** Assets and UI style haven't been discussed yet, and the art may end up hand-made.
- **Manual (self-made) quests.** The board is Canvas-only for now.
- **Early-completion bonus.** No reward tiers, multipliers or bonus cutoffs. Whether there's ever an earliness bonus, and what shape it takes, is still open.

### Platform (2026-11-29)

- **Hosted web app, built with SvelteKit,** rather than a desktop app. Phone access matters; native-only features (widgets, more reliable notifications) aren't needed for now.

### Desktop app (2026-12-28)

Revises the Platform decision above. Installed on the host PC since 2026-12-28. The Node version (`src/lib/server`, `scripts/gate-watcher.ts`) is kept for now as a way back.

- **Tauri desktop app with the server written in Rust,** replacing the Node server. Chosen over Electron, GPUI, and bundling a JavaScript runtime.
- **Phones and other devices still use the board in a browser,** served by the desktop app over Tailscale.
- **Other Windows computers use the same installer.** With `GATE_URL` set, the app shows the host's board instead of running its own.
- **Settings are changed in the app's own window, per computer,** not on the board's web page: the Canvas URL is a credential, and each computer has its own host and games.
- **Updates come from GitHub releases, and you choose when to install them.** The app finds and downloads them by itself. Installing needs administrator rights, because the play gate runs as administrator from Program Files; updating silently would need the gate to install whatever it's given, which isn't worth the risk.
- **The Svelte UI stays,** built as static files that call the Rust server's API.

### v1 mock-up details (2026-11-29)

- **Storage: SQLite.**
- **Syncing: on page load when the last sync is over 10 minutes old, or with the Refresh button.** No background timer. (Revised 2026-11-29: syncing on every load made every page view and button click wait about 1.5 s for the Canvas feed.)
- **Rewards: just a counter** that goes up when an assignment is completed. No currency rules beyond that.
- **No shop in v1.** It waits until assets have been figured out.
- **Missed assignments leave the board.** Anything past its due date and not marked done is no longer shown. It stays in the database, so a penalty can be applied to it later.
- **Tasks can be discarded** (practice sets, announcements and other things that aren't real tasks). A discarded task leaves the board, isn't counted and isn't missed. It stays in the database so the feed doesn't post it again, and it can be restored until its due date.
- **Assignments are marked done by hand.** There's no Canvas API access (see Reference notes), so the app can't verify submissions. Canvas supplies the assignments; you supply "done".

### Play gate (2026-12-06)

- **Games are a reward, locked until the work is done.** The board decides (`/api/gate`); a watcher on each device enforces it. PC first (`scripts/gate-watcher.ts`, starts with Genshin Impact); phones may follow.
- **It's a commitment device, not a lock.** Completion is marked by hand, so it can always be got around. It fails open when the board is unreachable.
- **Other computers (e.g. the laptop) run their own watcher** that asks the board on the host PC. When they can't reach it (PC asleep, away from home), they stay unlocked. Chosen over staying locked or reusing the last answer.
- **The host PC reuses the board's last answer for up to 15 minutes** when the board doesn't respond (2026-12-28). There it means the board is slow or restarting, and those outages used to unlock games. Only in the Rust gate (`crates/gate`).

### Hosting and settings (2026-12-06)

- **One host runs the board; other devices reach it over Tailscale** (`tailscale serve`, HTTPS, tailnet only). The board listens on 127.0.0.1 only.
- **Settings live in `.env`**, documented in `.env.example`: which services to pull from (`SOURCES`), the board's port (`PORT`, default 7531, away from Vite's 5173), credentials, and the play gate's options.
- **Task sources are pluggable.** Each service is a module behind one interface (`src/lib/server/sources/`), switched on by listing it in `SOURCES`. Canvas is the only one so far; others (e.g. Renshuu) aren't designed yet.

---

## Ideas (not decided)

Nothing here is a commitment. These are things that came up and may or may not be used.

**Core loop**
- Open the app → bulletin board → work gets stamped done → get paid → spend.
- Keep the board about one click away, since it'd be checked several times a day.

**Board**
- Notices posted when a task first appears, expiring at the due date, stamped when completed.
- How to sort or group the board (by course, by urgency).

**Rewards**
- A currency that only comes from verified Canvas completions, spent on real-life rewards. (Verification isn't currently possible without API access.)
- Some kind of early-completion bonus later. Shape, amounts and whether to have one at all are open.
- Possibly a penalty for missed assignments (not implemented). Assignments that were already past due when the board first saw them shouldn't count.
- A second currency for building up a personal scene, possibly themed by course.

**Shop**
- Each self-hoster defines their own shop.
- Ideas for real-life rewards: pricing them by "days of work", cooldowns, vouchers recorded when redeemed.

**Hub / world**
- A personal scene that fills up over time; objects in it could open menus (board, stats, settings).
- Avoiding punishment mechanics (decay, wilting).
- Side-on vs isometric.

**Visuals**
- Animation and sound feedback for stamping and payouts ("juice").
- A paper / corkboard look done mostly in CSS.
- Possibly hand-drawn assets.

**Hosting and access**
- Running on a PC and reaching it from a phone via Tailscale (`tailscale serve` for HTTPS), or Cloudflare Tunnel.
- Installing it to the phone's home screen (PWA).
- Docker + `docker compose`, settings in `.env`, a daily reset hour.
- An hourly background sync (instead of syncing on page load).
- Login via a single password, or relying on Tailscale for access.
- Push notifications for deadlines; wrapping it with Capacitor if web isn't enough.

**Data**
- An append-only ledger, with balances computed from it, so reward rules could be changed and replayed later.
- Keeping core logic in plain TypeScript modules independent of SvelteKit.

---

## Reference notes (facts, not decisions)

- **Canvas data:** the planner snapshot only has a yes/no `submitted` flag; the submissions API has `submitted_at` (one extra request per course). Each event has a `course` field.
- **The Canvas feed URL is a credential** and should be treated like an API key.
- **No Canvas API token:** the school restricts personal access tokens. portfolio-2 gets planner data only through an interactive NetID + Duo browser sign-in, which a server can't do unattended.
- **Reusable code in portfolio-2:** ICS parser in `src/data/canvas.ts`, planner fetch in `scripts/canvas-sync.ts`.
- **Asset licensing for a public, self-hostable repo:** assets get redistributed, so they need licenses that allow it (CC0 or CC-BY with credit). Many itch.io packs don't allow sharing raw files.
  - Kenney.nl (CC0), game-icons.net (CC-BY 3.0), Freesound.org (filter by CC0), Google Fonts (OFL).
- **Browsers block audio** until the user has interacted with the page once.
- **iOS Web Push** only works once the web app is installed to the home screen (iOS 16.4+).
