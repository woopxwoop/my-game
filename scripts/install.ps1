# One-step Windows setup. Run from the repo folder in PowerShell:
#
#   .\scripts\install.ps1                      This PC hosts the board: installs dependencies,
#                                              builds it, starts it at sign-in, shares it on your
#                                              tailnet with `tailscale serve`, and gates games here.
#   .\scripts\install.ps1 -NoGate              Same, without the play gate on this PC.
#   .\scripts\install.ps1 -GateUrl <url>       Another Windows device: only the play gate, asking the
#                                              board at <url> (the host prints it, e.g.
#                                              https://my-pc.tail1234.ts.net/api/gate). No build needed.
#   .\scripts\install.ps1 -Uninstall           Remove the sign-in tasks and the tailscale serve entry.
#
# Re-run it after pulling updates. It asks for administrator rights once (UAC): the
# gate has to run elevated to close games that run as administrator.
# Logs: data\board.log and data\gate-watcher.log.
param(
	[string]$GateUrl,
	[switch]$NoGate,
	[switch]$Uninstall,
	# Internal: set when the script re-launches itself elevated.
	[string]$NodePath,
	[switch]$Elevated
)
$ErrorActionPreference = 'Stop'
$Repo = Split-Path -Parent $PSScriptRoot
$Port = 5173 # keep in sync with BOARD_PORT in vite.config.ts and the watcher's default
$BoardTask = 'Bulletin Board server'
$GateTask = 'Bulletin Board gate watcher'
$IsBoardHost = -not $GateUrl

if ($Elevated) {
	# This runs in its own window: keep errors on screen.
	trap { Write-Host $_ -ForegroundColor Red; Read-Host 'Press Enter to close'; break }
}

function Write-Step($msg) { Write-Host "==> $msg" -ForegroundColor Cyan }

function Find-Tailscale {
	$cmd = Get-Command tailscale -ErrorAction SilentlyContinue
	if ($cmd) { return $cmd.Source }
	$default = 'C:\Program Files\Tailscale\tailscale.exe'
	if (Test-Path $default) { return $default }
	return $null
}

# Stops a running board/gate started by an earlier install (the task's cmd.exe and its node child).
function Stop-Instance($marker) {
	Get-CimInstance Win32_Process -Filter "Name='cmd.exe'" |
		Where-Object { $_.CommandLine -like "*$Repo*" -and $_.CommandLine -like "*$marker*" } |
		ForEach-Object { & taskkill.exe /T /F /PID $_.ProcessId 2>&1 | Out-Null }
}

function Register-HiddenTask($name, $cmd, $runLevel) {
	# conhost --headless runs the console program without a window.
	$action = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless cmd.exe /c `"$cmd`"" -WorkingDirectory $Repo
	$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
	$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
	# Interactive, so the gate's "finish your tasks first" message box shows on your desktop.
	$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel $runLevel
	$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
		-ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) `
		-MultipleInstances IgnoreNew -StartWhenAvailable
	Stop-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
	Register-ScheduledTask -TaskName $name -Action $action -Trigger $trigger -Principal $principal `
		-Settings $settings -Force | Out-Null
	Start-ScheduledTask -TaskName $name
}

# ---------------------------------------------------------------------------
# Elevated part: (re)register the sign-in tasks.
# ---------------------------------------------------------------------------
if ($Elevated) {
	New-Item -ItemType Directory -Force (Join-Path $Repo 'data') | Out-Null
	if ($Uninstall) {
		foreach ($t in $BoardTask, $GateTask) {
			Stop-ScheduledTask -TaskName $t -ErrorAction SilentlyContinue
			Unregister-ScheduledTask -TaskName $t -Confirm:$false -ErrorAction SilentlyContinue
		}
		Stop-Instance 'node.exe" --env-file-if-exists=.env build'
		Stop-Instance 'gate-watcher.ts'
		Write-Host 'Removed the sign-in tasks.'
		Start-Sleep -Seconds 2
		return
	}
	if ($IsBoardHost) {
		Write-Step 'Starting the board at sign-in'
		Stop-Instance 'node.exe" --env-file-if-exists=.env build'
		$cmd = "cd /d `"$Repo`" && set HOST=127.0.0.1&& set PORT=$Port&& `"$NodePath`" --env-file-if-exists=.env build >> data\board.log 2>&1"
		Register-HiddenTask $BoardTask $cmd 'Limited'
	}
	if (-not $NoGate) {
		Write-Step 'Starting the play gate at sign-in'
		Stop-Instance 'gate-watcher.ts'
		$cmd = "cd /d `"$Repo`" && `"$NodePath`" --env-file-if-exists=.env scripts\gate-watcher.ts >> data\gate-watcher.log 2>&1"
		Register-HiddenTask $GateTask $cmd 'Highest'
	}
	Write-Host 'Done.' -ForegroundColor Green
	Start-Sleep -Seconds 2
	return
}

# ---------------------------------------------------------------------------
# Normal part: checks, dependencies, build, .env, tailscale serve.
# ---------------------------------------------------------------------------
Set-Location $Repo

if (-not $Uninstall) {
	Write-Step 'Checking Node.js'
	if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
		throw 'Node.js not found. Install Node 24 LTS or newer from https://nodejs.org (or: winget install OpenJS.NodeJS.LTS), then open a new terminal.'
	}
	$version = [version]((& node -p 'process.versions.node').Trim())
	if ($version -lt [version]'22.18.0') { throw "Node $version is too old: 22.18 or newer is needed (24 LTS recommended)." }

	# Version managers (fnm, nvm, Volta) hand out a per-shell folder that disappears
	# later; follow links to the real install so the sign-in tasks keep working.
	$NodePath = (& node -p 'process.execPath').Trim()
	$dir = Get-Item (Split-Path -Parent $NodePath)
	if ($dir.LinkType -and $dir.Target) { $NodePath = Join-Path @($dir.Target)[0] 'node.exe' }
	Write-Host "    node $version at $NodePath"
}

if ($IsBoardHost -and -not $Uninstall) {
	$envFile = Join-Path $Repo '.env'
	if (-not (Test-Path $envFile)) {
		Write-Step 'Creating .env'
		Write-Host '    Canvas: Calendar > "Calendar Feed" (bottom right) > copy the URL.'
		Write-Host '    Treat it like a password: anyone with it can read your calendar.'
		$feed = Read-Host '    Paste your Canvas calendar feed URL (Enter to skip for now)'
		Set-Content -Path $envFile -Value "CANVAS_FEED_URL=$($feed.Trim())" -Encoding utf8
	}

	Write-Step 'Installing dependencies'
	if (Get-Command pnpm -ErrorAction SilentlyContinue) { $pnpm = @('pnpm') }
	elseif (Get-Command corepack -ErrorAction SilentlyContinue) { $pnpm = @('corepack', 'pnpm') }
	else { $pnpm = @('npx', '--yes', 'pnpm@11') }
	$exe, $pre = $pnpm
	& $exe @pre install --frozen-lockfile
	if ($LASTEXITCODE) { throw 'pnpm install failed.' }

	Write-Step 'Building the board'
	& $exe @pre build
	if ($LASTEXITCODE) { throw 'Build failed.' }
}

if ($GateUrl) {
	$envFile = Join-Path $Repo '.env'
	$lines = @(if (Test-Path $envFile) { Get-Content $envFile | Where-Object { $_ -notmatch '^\s*GATE_URL\s*=' } })
	$lines += "GATE_URL=$GateUrl"
	Set-Content -Path $envFile -Value $lines -Encoding utf8
	Write-Host "    Saved GATE_URL=$GateUrl to .env"
}

# Admin part (sign-in tasks), in an elevated window.
Write-Step 'Registering sign-in tasks (approve the administrator prompt)'
$forward = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-Elevated')
if ($Uninstall) { $forward += '-Uninstall' } else { $forward += @('-NodePath', "`"$NodePath`"") }
if ($GateUrl) { $forward += @('-GateUrl', "`"$GateUrl`"") }
if ($NoGate) { $forward += '-NoGate' }
$p = Start-Process powershell -Verb RunAs -Wait -PassThru -ArgumentList $forward
if ($p.ExitCode) { throw 'The administrator step failed (see its window).' }

if (-not $IsBoardHost) {
	Write-Host "`nThe play gate runs at sign-in and asks $GateUrl." -ForegroundColor Green
	return
}

$ts = Find-Tailscale
if ($Uninstall) {
	if ($ts) { & $ts serve --https=443 off 2>&1 | Out-Null }
	Write-Host 'Uninstalled. Your .env and data\ (the database) are left in place.' -ForegroundColor Green
	return
}

# Share the board on the tailnet.
$local = "http://localhost:$Port"
if (-not $ts) {
	Write-Host "`nTailscale isn't installed, so the board is only on this PC: $local" -ForegroundColor Yellow
	Write-Host 'Install it from https://tailscale.com/download and re-run this script to reach it from other devices.'
	return
}
Write-Step 'Sharing the board on your tailnet'
$status = & $ts status --json | ConvertFrom-Json
if ($status.BackendState -ne 'Running') { throw "Tailscale isn't connected. Sign in to Tailscale, then re-run this script." }
if (-not $status.CurrentTailnet.MagicDNSEnabled -or -not $status.CertDomains) {
	Write-Host '    Turn on MagicDNS and HTTPS Certificates for your tailnet first:' -ForegroundColor Yellow
	Write-Host '    https://login.tailscale.com/admin/dns'
	Read-Host '    Press Enter once both are on'
}
Write-Host '    (If Tailscale prints a link to enable Serve, open it; this continues afterwards.)'
& $ts serve --bg $Port
if ($LASTEXITCODE) { throw 'tailscale serve failed.' }

$url = 'https://' + $status.Self.DNSName.TrimEnd('.')
Write-Host ''
Write-Host "The board:      $url   (and $local on this PC)" -ForegroundColor Green
Write-Host 'On other Windows devices, to gate games there too:'
Write-Host "    .\scripts\install.ps1 -GateUrl $url/api/gate"
