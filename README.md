# Bulletin Board

A self-hosted, gamified todo list. Tasks from the services you use (Canvas so
far) are posted on a board; stamp them done to earn rewards. An optional **play gate** closes chosen games on
your Windows computers until the work that's due is finished.

One machine (the **host**) runs the board. Your other devices reach it privately
through [Tailscale](https://tailscale.com), so nothing is exposed to the internet.

```
 phone / laptop ──tailnet (HTTPS)──▶ host: tailscale serve ─▶ board on 127.0.0.1:7531
 each Windows PC: gate watcher ──asks /api/gate every 30 s──┘
```

## What you need

- **Node.js 24 LTS** or newer (22.18+ works) — [nodejs.org](https://nodejs.org), or `winget install OpenJS.NodeJS.LTS`
- **Git**, to download this repo — or download it as a ZIP from GitHub
- **Tailscale** on every device, signed in to the same account — [tailscale.com/download](https://tailscale.com/download) (free for personal use)
- Your **Canvas calendar feed URL**: in Canvas open *Calendar* → *Calendar Feed* (bottom right) and copy the link. Treat it like a password: anyone with it can read your calendar.

## Set up the host (Windows)

Pick a computer that's on most of the time. In PowerShell:

```powershell
git clone <this repo's URL> bulletin-board
cd bulletin-board
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

The script:

1. checks Node, asks for your Canvas feed URL and saves it to `.env`;
2. installs dependencies and builds the board;
3. starts the board at sign-in, hidden (`data\board.log`);
4. starts the play gate at sign-in (`data\gate-watcher.log`). Skip it with `-NoGate`;
5. shares the board on your tailnet with `tailscale serve`, and prints its address,
   e.g. `https://my-pc.tail1234.ts.net`.

It asks for administrator rights once, for the play gate (see below). The first
time, Tailscale may ask you to turn on **MagicDNS**, **HTTPS Certificates** and
**Serve** for your tailnet; the script prints the links and waits.

Open the printed address on your phone or any device on your tailnet. On the
host itself, `http://localhost:7531` works too (or whatever `PORT` you set).

**Updating:** `git pull`, then run the install command again.
**Removing:** `powershell -ExecutionPolicy Bypass -File scripts\install.ps1 -Uninstall`
(keeps `.env` and your database in `data\`).

## Add the play gate to another Windows computer

Each gated computer needs a copy of the repo and Node, but no build or Canvas URL:

```powershell
git clone <this repo's URL> bulletin-board
cd bulletin-board
powershell -ExecutionPolicy Bypass -File scripts\install.ps1 -GateUrl https://my-pc.tail1234.ts.net/api/gate
```

Use the address the host printed, with `/api/gate` on the end.

**How the gate behaves**

- While anything due is unfinished, launching a blocked game closes it and shows the
  list of tasks to finish. A game that was already running when the board locked
  is left alone until you close it.
- If the board can't be reached (host asleep, you're away from home without
  Tailscale), games stay **unlocked**. It's a commitment device, not a lock.
- Blocked games default to Genshin Impact. Change them with `BLOCKED_APPS` in
  `.env`, e.g. `BLOCKED_APPS=GenshinImpact.exe,LeagueClient.exe` (names as shown in
  Task Manager → Details), then run the install command again.
- It runs as administrator because games that run elevated can't be closed otherwise.

## Add the play gate to a phone

Phones don't let one app close another, so there's no watcher to install. What
the board offers instead is a small endpoint any automation tool can ask:

```
GET https://<your-host>.<tailnet>.ts.net/api/gate
→ {"locked":true,"blocking":[...]}
```

`"locked":true` means there are tasks left. Set up whatever automation app you
already use on your phone to do this:

1. **When** one of your games is opened,
2. **request** the gate URL above,
3. **if** the response contains `"locked":true`, go back to the home screen (and
   optionally show a "Finish your tasks first" notification).

The phone also needs to stay on the tailnet; on Android, turn on **Always-on
VPN** for Tailscale (*Settings → Network & internet → VPN →* ⚙ next to
Tailscale), and let the automation app ignore battery optimisation so it isn't
stopped in the background.

**Test it:** while something is due, open the game; you should land back on the
home screen. Then turn Tailscale off and open it again: it should open normally.

Treat the request failing (no network, host asleep) as unlocked, the same way
the PC gate fails open. A phone gate only checks at launch and is easy to switch
off, so it's a nudge rather than a lock. This repo doesn't ship or test a phone
setup.

## Host on a Raspberry Pi or other Linux box

Any always-on Linux machine with Node 22.18+ works, e.g. a Raspberry Pi Zero 2 W or
newer. (Microcontrollers like the ESP32 can't run it: they have no OS and far too
little memory for Node.) The play gate itself is Windows-only, so your Windows
computers run `install.ps1 -GateUrl …` pointing at the Pi.

```sh
curl -fsSL https://tailscale.com/install.sh | sh && sudo tailscale up
git clone <this repo's URL> bulletin-board && cd bulletin-board
corepack enable    # or: npm install -g pnpm
pnpm install --frozen-lockfile
cp .env.example .env && nano .env    # set CANVAS_FEED_URL (and PORT if you like)
pnpm build                           # again after changing PORT
```

Run it as a service: save this as `/etc/systemd/system/bulletin-board.service`,
replacing `pi` and the path with your user and folder:

```ini
[Unit]
Description=Bulletin Board
After=network-online.target

[Service]
User=pi
WorkingDirectory=/home/pi/bulletin-board
Environment=HOST=127.0.0.1
ExecStart=/usr/bin/env node --env-file-if-exists=.env build
Restart=always

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl enable --now bulletin-board
sudo tailscale serve --bg 7531    # your PORT; prints the https://…ts.net address
```

## Moving to a new host

Your completed and discarded tasks and your reward count live only in the
database. Canvas can resend the assignments, but not what you've marked done, so
copy the database or finished work comes back as open (and can lock the gate).

1. **On the old host**, stop the board:
   `powershell -ExecutionPolicy Bypass -File scripts\install.ps1 -Uninstall`
2. **Copy to the new host's repo folder:** `.env` and `data\board.sqlite`, plus
   `board.sqlite-wal` and `board.sqlite-shm` if they exist (they can hold the most
   recent changes).
3. **Optional, to keep the same address:** in the Tailscale admin console
   (*Machines*), rename the old machine to something else, then rename the new one
   to the old name. Bookmarks and every `GATE_URL` keep working. Do this before
   step 4.
4. **On the new host**, run the normal install command (or the Linux steps above).
   It reuses `.env` and prints the board's address.
5. **If the address changed**, re-run `install.ps1 -GateUrl <new address>/api/gate`
   on every gated computer, including the old host if it should stay gated.

## Settings (`.env`)

Everything is set in `.env` in the repo folder; [.env.example](.env.example) lists
every setting with its default. After changing one, run the install command again
so the board picks it up.

| Setting           | Where       | Meaning                                                              |
| ----------------- | ----------- | -------------------------------------------------------------------- |
| `SOURCES`         | host        | Services to pull tasks from, comma-separated. Default `canvas`.      |
| `PORT`            | host        | Port the board listens on. Default `7531`. Use one from 1024–49151.  |
| `CANVAS_FEED_URL` | host        | Canvas calendar feed URL (for the `canvas` source).                  |
| `DATABASE_PATH`   | host        | SQLite file. Default `data/board.sqlite`.                            |
| `GATE_URL`        | gated PCs   | Board's gate address. Leave unset on the host.                       |
| `BLOCKED_APPS`    | gated PCs   | Comma-separated `.exe` names to close while locked.                  |
| `POLL_SECONDS`    | gated PCs   | How often the gate checks. Default 30.                               |

**Changing the port** only affects the host: phones, laptops and other gated PCs
use the tailnet address, which stays the same.

**Sources:** each one adds its tasks to the same board. If one fails (say, a
service is down), the others still sync and the banner names the one that failed.
Turning a source off stops new tasks from it; ones already on the board stay
until they're due.

## Checking that it's running

On any Windows computer you set up:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\status.ps1
```

(or `pnpm status`). It shows whether the board is running and reachable on your
tailnet (on the host), whether the play gate is running and can reach the board,
whether games are locked, and the last lines of the gate's log. Anything wrong is
marked FAIL with a suggested fix. It changes nothing.

## Troubleshooting

- **The page doesn't load from another device:** check both devices show as
  connected in the Tailscale app, and run `tailscale serve status` on the host; it
  should list `proxy http://127.0.0.1:7531`.
- **"Sync failed" banner:** it names the source. Usually its setting in `.env` is
  missing or wrong (e.g. `CANVAS_FEED_URL`), or `SOURCES` has a typo. Fix it, then
  run the install command again.
- **Games aren't closed:** see `data\gate-watcher.log`. "Can't reach the board"
  means `GATE_URL` is wrong or the host is off; "access denied" means the watcher
  isn't running as administrator, so re-run the install command.
- **Scripts are disabled on this system:** use the
  `powershell -ExecutionPolicy Bypass -File …` form shown above.

## Development

> **In progress:** the board is moving from Node to a Rust server and a desktop app (see
> [DESIGN.md](DESIGN.md)). On this branch the board runs from source only: the installer
> and the setup steps above are for the Node version on the `main` branch.

The page is Svelte (`src/`), built to static files in `dist/`. The Rust server
(`crates/server`) serves it along with the API. You need Node, pnpm and
[Rust](https://rustup.rs). If the installed board is running on the same computer, give
this one its own port and database:

```powershell
pnpm install
pnpm build
$env:PORT = 7632; $env:DATABASE_PATH = "data/rust-dev.sqlite"
cargo run    # http://localhost:7632
```

**The desktop app** (`crates/desktop`, Tauri) runs the same server, with a window and a tray
icon. Closing the window keeps it running; quit from the tray icon.

```powershell
pnpm build
$env:PORT = 7633; $env:BOARD_DIR = "data/app-dev"    # settings and database go here
pnpm app
```

Without `BOARD_DIR` it uses `%APPDATA%\app.bulletin-board.desktop`. `cargo test` and
`cargo run` cover only the server; add `--workspace` to include the app.

`pnpm run installer` builds a Windows installer in `target/release/bundle/nsis/`. It installs
the app and the play gate for all users, and starts the gate at sign-in. Turn on **Start at
sign-in** in the tray menu for the app itself.

While working on the page, leave the server running and use `pnpm dev`
(http://localhost:5174) for live reload. Checks: `cargo test`, `pnpm test`, `pnpm check`.
`pnpm gate` runs the play gate (`crates/gate`) in the foreground, logging to
`data/gate.log`. It needs an administrator terminal to close games that run as one.

**Adding a source:** write a module in `crates/server/src/` that implements `Source` (see
`sources.rs` for the contract and `canvas.rs` for an example), add it to `all_sources`,
declare its settings in `config.rs` and `.env.example`, and it can be turned on with
`SOURCES`. Design notes and decisions live
in [DESIGN.md](DESIGN.md).
