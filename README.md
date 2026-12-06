# Bulletin Board

A self-hosted, gamified todo list. Your Canvas assignments are posted on a board;
stamp them done to earn rewards. An optional **play gate** closes chosen games on
your Windows computers until the work that's due is finished.

One machine (the **host**) runs the board. Your other devices reach it privately
through [Tailscale](https://tailscale.com), so nothing is exposed to the internet.

```
 phone / laptop ──tailnet (HTTPS)──▶ host: tailscale serve ─▶ board on 127.0.0.1:5173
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
host itself, `http://localhost:5173` works too.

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

## Host on a Raspberry Pi or other Linux box

Any always-on Linux machine with Node 22.18+ works, e.g. a Raspberry Pi Zero 2 W or
newer. (Microcontrollers like the ESP32 can't run it: they have no OS and far too
little memory for Node.) The play gate itself is Windows-only, so your Windows
computers run `install.ps1 -GateUrl …` pointing at the Pi.

```sh
curl -fsSL https://tailscale.com/install.sh | sh && sudo tailscale up
git clone <this repo's URL> bulletin-board && cd bulletin-board
corepack enable    # or: npm install -g pnpm
pnpm install --frozen-lockfile && pnpm build
cp .env.example .env && nano .env    # set CANVAS_FEED_URL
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
Environment=HOST=127.0.0.1 PORT=5173
ExecStart=/usr/bin/env node --env-file-if-exists=.env build
Restart=always

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl enable --now bulletin-board
sudo tailscale serve --bg 5173    # prints the https://…ts.net address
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

| Variable          | Where       | Meaning                                                          |
| ----------------- | ----------- | ---------------------------------------------------------------- |
| `CANVAS_FEED_URL` | host        | Canvas calendar feed URL. Required for the board to show tasks.  |
| `DATABASE_PATH`   | host        | SQLite file. Default `data/board.sqlite`.                        |
| `GATE_URL`        | gated PCs   | Board's gate address. Default `http://localhost:5173/api/gate`.  |
| `BLOCKED_APPS`    | gated PCs   | Comma-separated `.exe` names to close while locked.              |
| `POLL_SECONDS`    | gated PCs   | How often the gate checks. Default 30.                           |

## Troubleshooting

- **The page doesn't load from another device:** check both devices show as
  connected in the Tailscale app, and run `tailscale serve status` on the host; it
  should list `proxy http://127.0.0.1:5173`.
- **"Sync failed" banner:** the Canvas URL in `.env` is missing or wrong. Fix it,
  then run the install command again (or restart the board).
- **Games aren't closed:** see `data\gate-watcher.log`. "Can't reach the board"
  means `GATE_URL` is wrong or the host is off; "access denied" means the watcher
  isn't running as administrator, so re-run the install command.
- **Scripts are disabled on this system:** use the
  `powershell -ExecutionPolicy Bypass -File …` form shown above.

## Development

```powershell
pnpm install
pnpm dev     # http://localhost:5174, alongside the installed board on 5173
pnpm test
pnpm check
```

`pnpm gate` runs the play gate in the foreground. Design notes and decisions live
in [DESIGN.md](DESIGN.md).
