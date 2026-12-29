# Bulletin Board

A self-hosted, gamified todo list. Tasks from the services you use (Canvas so
far) are posted on a board; stamp them done to earn rewards. An optional **play gate** closes chosen games on
your Windows computers until the work that's due is finished.

One computer (the **host**) runs the board. Your other devices reach it privately
through [Tailscale](https://tailscale.com), so nothing is exposed to the internet.

```
 phone / laptop ──tailnet (HTTPS)──▶ host: tailscale serve ─▶ board on 127.0.0.1:7531
 each Windows PC: play gate ──asks /api/gate every 30 s──┘
```

## What you need

- A **Windows** computer that's on most of the time, to host the board ([Linux works too](#host-on-a-raspberry-pi-or-other-linux-box), without the app)
- **Tailscale** on every device, signed in to the same account — [tailscale.com/download](https://tailscale.com/download) (free for personal use). Not needed if you only use the board on the host.
- Your **Canvas calendar feed URL**: in Canvas open *Calendar* → *Calendar Feed* (bottom right) and copy the link. Treat it like a password: anyone with it can read your calendar.

## Get the installer

Download `Bulletin-Board-setup.exe` from the
[latest release](https://github.com/woopxwoop/my-game/releases/latest). Windows may warn
that it doesn't know the publisher, because the installer has no paid certificate; choose
*More info → Run anyway*.

Or build it yourself, which needs:

- **Node.js 24 LTS** or newer (22.18+ works) — [nodejs.org](https://nodejs.org) — and **pnpm** (`npm install -g pnpm`)
- **Rust** — [rustup.rs](https://rustup.rs), which also offers to install the C++ build tools it needs
- **Git**

```powershell
git clone <this repo's URL> bulletin-board
cd bulletin-board
pnpm install
pnpm run installer
```

The installer is in `target\release\bundle\nsis\`.

## Set up the host

1. **Run the installer.** It asks for administrator rights, because the play gate needs
   them to close games that run as administrator.
2. **Open Bulletin Board.** It adds an icon to the system tray, near the clock, and opens
   its settings the first time.
3. **Add your Canvas URL** there and choose **Save**.
4. **Turn on Start at sign-in** in the tray menu.
5. **Share it with your other devices**, in PowerShell:

   ```powershell
   tailscale serve --bg 7531
   ```

   This prints the board's address, e.g. `https://my-pc.tail1234.ts.net`, and keeps
   working after a restart. The first time, Tailscale may ask you to turn on
   **MagicDNS**, **HTTPS Certificates** and **Serve**; follow the links it prints.

Open that address on your phone or any device on your tailnet. Closing the app's window
leaves the board running; **Quit** in the tray menu stops it.

**Updating:** the app looks for a new version when it starts and every 6 hours, and
downloads it. *Check for updates*, in the window's menu bar and the tray menu, then turns
into *Install update*. Choose it and allow it when Windows asks; the app opens again by
itself. Nothing is installed until you do. Versions before 0.3.0 can't do this, so run the
newer installer once.

**Removing:** uninstall Bulletin Board in Windows *Settings → Apps*, and run
`tailscale serve --https=443 off`. Your settings and database stay in
`%APPDATA%\app.bulletin-board.desktop` unless you choose to delete them.

## Add another Windows computer

Use the same installer. This computer then shows the host's board, and its play gate
asks the host.

1. Run the installer and open Bulletin Board.
2. In the settings, choose **Uses the board on another computer**, enter the address the
   host printed, e.g. `https://my-pc.tail1234.ts.net`, and choose **Save**.

The gate runs whether or not the app is open, so **Start at sign-in** is optional here.

**How the gate behaves**

- While anything due today is unfinished, launching a blocked game closes it and shows the
  list of tasks to finish. A game that was already running when the board locked
  is left alone until you close it.
- If another computer can't reach the board (host asleep, you're away from home without
  Tailscale), games there stay **unlocked**. It's a commitment device, not a lock.
- On the host itself, the gate keeps the board's last answer for up to 15 minutes if the
  board doesn't respond, then unlocks.
- Blocked games default to Genshin Impact. Change them in the settings, using names as shown
  in Task Manager → Details, e.g. `LeagueClient.exe`.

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

Any always-on Linux machine that can build Rust programs works, e.g. a Raspberry Pi 4 or
newer. (Microcontrollers like the ESP32 can't run it.) It runs the server without the
app. Your Windows computers use the installer with `GATE_URL`, as above.

You need Node, pnpm and Rust, as in [Get the installer](#get-the-installer), and a C
compiler (`sudo apt install build-essential`).

```sh
curl -fsSL https://tailscale.com/install.sh | sh && sudo tailscale up
git clone <this repo's URL> bulletin-board && cd bulletin-board
pnpm install --frozen-lockfile && pnpm build
cargo build --release
cp .env.example .env && nano .env    # set CANVAS_FEED_URL (and PORT if you like)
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
ExecStart=/home/pi/bulletin-board/target/release/board-server
Restart=always

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl enable --now bulletin-board
sudo tailscale serve --bg 7531    # your PORT; prints the https://…ts.net address
```

The Rust server hasn't been tried on Linux yet.

## Moving to a new host

Your completed and discarded tasks live only in the database. Canvas can resend the
assignments, but not what you've marked done, so copy the database or finished work
comes back as open (and can lock the gate).

1. **On the old host**, quit the app from its tray icon.
2. **On the new host**, set it up as above, then quit the app there too.
3. **Copy** `.env` and the `data` folder from `%APPDATA%\app.bulletin-board.desktop` on the
   old host to the same place on the new one, replacing what's there. (On Linux: the repo
   folder.)
4. **Optional, to keep the same address:** in the Tailscale admin console
   (*Machines*), rename the old machine to something else, then rename the new one
   to the old name. Bookmarks and your other computers keep working.
5. **Open the app** on the new host, and run `tailscale serve --bg 7531` there.
6. **On the old host**, run `tailscale serve --https=443 off`. Then uninstall the app, or
   change its settings to use the board on the new host. If the address changed, update it
   on your other computers too.

## Coming from the Node version

Before the desktop app, the board was installed with `scripts\install.ps1`. To switch a
computer over:

1. **Before updating the repo**, stop the old version with its own script:
   `powershell -ExecutionPolicy Bypass -File scripts\install.ps1 -Uninstall`
   (already updated? Get the script back with
   `git checkout 3be6d8b -- scripts/install.ps1`).
2. Install the app and open it once, then quit it from the tray icon.
3. **On the host**, copy `.env` and the `data` folder from the repo to
   `%APPDATA%\app.bulletin-board.desktop`, replacing what's there. If `.env` has no `PORT`,
   add `PORT=7531` and run `tailscale serve --bg 7531`.
   **On other computers**, copy only `.env`.
4. Open the app and turn on **Start at sign-in**.

## Settings

In the app, choose **Settings** in its window or its tray menu. Saving applies them right
away. They belong to that computer, and can't be seen or changed from the board's web page,
because the Canvas URL works like a password.

They are kept in a `.env` file, which **Show settings file** in the settings opens. When
running from source it's in the repo folder. [.env.example](.env.example) lists every setting
with its default. After editing it by hand, quit the app and open it again; the play gate
notices by itself. `SOURCES` and `DATABASE_PATH` can only be changed there.

| Setting           | Where       | Meaning                                                              |
| ----------------- | ----------- | -------------------------------------------------------------------- |
| `SOURCES`         | host        | Services to pull tasks from, comma-separated. Default `canvas`.      |
| `PORT`            | host        | Port the board listens on. Default `7531`. Use one from 1024–49151.  |
| `CANVAS_FEED_URL` | host        | Canvas calendar feed URL (for the `canvas` source).                  |
| `DATABASE_PATH`   | host        | SQLite file. Default `data/board.sqlite`, next to `.env`.            |
| `GATE_URL`        | other PCs   | The host's gate address. Leave unset on the host.                    |
| `BLOCKED_APPS`    | any PC      | Comma-separated `.exe` names to close while locked, or `none`.       |
| `POLL_SECONDS`    | any PC      | How often the gate checks. Default 30.                               |

**Changing the port** needs one more step on the host: run `tailscale serve --bg <new port>`
afterwards. Other devices use the tailnet address, which stays the same.

**Sources:** each one adds its tasks to the same board. If one fails (say, a
service is down), the others still sync and the banner names the one that failed.
Turning a source off stops new tasks from it; ones already on the board stay
until they're due.

## Checking that it's running

From the repo folder, on any Windows computer you set up:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\status.ps1
```

(or `pnpm status`). It shows whether the app, the board and the play gate are running,
whether the board is reachable on your tailnet, whether games are locked, and the last
lines of the gate's log. Anything wrong is marked FAIL with a suggested fix. It changes
nothing.

## Troubleshooting

- **The page doesn't load from another device:** check both devices show as
  connected in the Tailscale app, and run `tailscale serve status` on the host; it
  should list `proxy http://127.0.0.1:7531`.
- **"Not allowed from this address":** the board only answers to `localhost` and
  `*.ts.net` addresses.
- **"Sync failed" banner:** it names the source. Usually the Canvas URL in the settings is
  missing or wrong.
- **"Bulletin Board can't start":** usually another copy, or another program, is using
  the port. Close it, or change the port in the settings.
- **Games aren't closed:** see `data\gate.log` next to `.env`. "Can't reach the board"
  means the host's address is wrong or the host is off; "access denied" means the gate
  isn't running as administrator, so run the installer again.

## Publishing a new version

Installed apps get updates from this repo's GitHub releases.

1. Set the new `version` in `crates/desktop/Cargo.toml`, run `cargo check -p bulletin-board`
   so `Cargo.lock` follows, and commit both to `main`.
2. Push a tag for it: `git tag v0.3.1` and `git push origin v0.3.1`.

GitHub then runs the tests, builds the installer, signs it and publishes the release
(`.github/workflows/release.yml`).

**The signing key** is what makes installed apps trust an update. Its public half is in
`crates/desktop/tauri.conf.json`. The private half is the repo's Actions secret
`TAURI_SIGNING_PRIVATE_KEY`; never commit it. Keep a copy somewhere safe: without it,
installed apps refuse every later version and each needs a new installer by hand.

## Development

The page is Svelte (`src/`), built to static files in `dist/`. The Rust server
(`crates/server`) serves it along with the API. You need the same tools as for building
the installer. If the installed app is running on the same computer, give this one its
own port and database:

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
$env:PORT = 7633; pnpm app
```

Its settings and database are in `data/app-dev`; set `BOARD_DIR` to use another folder. `cargo test` and
`cargo run` cover only the server; add `--workspace` to include the app.

While working on the page, leave the server running and use `pnpm dev`
(http://localhost:5174) for live reload. Checks: `cargo test`, `pnpm test`, `pnpm check`.
`pnpm gate` runs the play gate (`crates/gate`) in the foreground, logging to
`data/gate.log`. It needs an administrator terminal to close games that run as one.

**Adding a source:** write a module in `crates/server/src/` that implements `Source` (see
`sources.rs` for the contract and `canvas.rs` for an example), add it to `all_sources`,
declare its settings in `config.rs` and `.env.example`, and it can be turned on with
`SOURCES`. Design notes and decisions live
in [DESIGN.md](DESIGN.md).
