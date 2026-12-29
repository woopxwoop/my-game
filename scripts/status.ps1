# Shows whether the board and the play gate are running on this computer, and whether
# the board is reachable over Tailscale. Changes nothing.
#
#   powershell -ExecutionPolicy Bypass -File scripts\status.ps1      (or: pnpm status)
param([int]$LogLines = 5)
$ErrorActionPreference = 'Continue'
$folder = Join-Path $env:APPDATA 'app.bulletin-board.desktop'
$problems = 0

function Show-Ok($label, $detail) { Write-Host '  OK   ' -ForegroundColor Green -NoNewline; Write-Host "$label  $detail" }
function Show-Info($label, $detail) { Write-Host '  --   ' -ForegroundColor DarkGray -NoNewline; Write-Host "$label  $detail" }
function Show-Bad($label, $detail, $fix) {
	Write-Host '  FAIL ' -ForegroundColor Red -NoNewline; Write-Host "$label  $detail"
	if ($fix) { Write-Host "         -> $fix" -ForegroundColor DarkGray }
	$script:problems++
}
function Get-Gate($url) {
	try { return Invoke-RestMethod $url -TimeoutSec 15 } catch { return $_.Exception.Message }
}

# KEY=VALUE lines from the app's .env. Comments are skipped, surrounding quotes removed.
$settings = @{}
$envFile = Join-Path $folder '.env'
if (Test-Path $envFile) {
	foreach ($line in Get-Content $envFile) {
		if ($line -match '^\s*([A-Za-z_]\w*)\s*=\s*(.*?)\s*$') {
			$settings[$Matches[1]] = $Matches[2] -replace '^(["''])(.*)\1.*$', '$2'
		}
	}
}
$port = if ($settings.PORT -match '^\d+') { [int]$Matches[0] } else { 7531 }
$isHost = -not $settings.GATE_URL
$gateUrl = if ($isHost) { "http://localhost:$port/api/gate" } else { $settings.GATE_URL }

# --- App ----------------------------------------------------------------------
Write-Host "`nApp" -ForegroundColor Cyan
if (-not (Test-Path $envFile)) { Show-Bad 'Settings' "none in $folder" 'Install Bulletin Board and open it once' }
if (Get-Process bulletin-board -ErrorAction SilentlyContinue) { Show-Ok 'Running' '' }
elseif ($isHost) { Show-Bad 'Running' 'no' 'Open Bulletin Board from the Start menu' }
else { Show-Info 'Running' 'no (only needed to see the board on this computer)' }

$run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').'Bulletin Board'
if ($run) { Show-Ok 'Start at sign-in' 'on' }
elseif ($isHost) { Show-Bad 'Start at sign-in' 'off' "Right-click the tray icon and turn it on, or other devices can't use the board after a restart" }
else { Show-Info 'Start at sign-in' 'off' }

$old = Get-ScheduledTask 'Bulletin Board server', 'Bulletin Board gate watcher' -ErrorAction SilentlyContinue | Where-Object State -ne 'Disabled'
if ($old) { Show-Bad 'Old version' "still set to start: $($old.TaskName -join ', ')" 'See "Coming from the Node version" in the README' }

# --- Board --------------------------------------------------------------------
Write-Host "`nBoard $(if ($isHost) { '(this computer hosts it)' } else { '(on another computer)' })" -ForegroundColor Cyan
$gate = Get-Gate $gateUrl
$answers = $gate -isnot [string]
if ($answers) { Show-Ok 'Responding' ($gateUrl -replace '/api/gate$') }
elseif ($isHost) { Show-Bad 'Responding' "nothing on port $port ($gate)" 'Quit Bulletin Board from its tray icon and open it again' }
else { Show-Bad 'Responding' "$gateUrl ($gate)" 'Is the host on, and are both computers on Tailscale? Until then games stay unlocked.' }

if ($isHost) {
	$ts = (Get-Command tailscale -ErrorAction SilentlyContinue).Source
	if (-not $ts -and (Test-Path "$env:ProgramFiles\Tailscale\tailscale.exe")) { $ts = "$env:ProgramFiles\Tailscale\tailscale.exe" }
	$status = if ($ts) { & $ts status --json 2>$null | ConvertFrom-Json }
	if (-not $ts) {
		Show-Info 'Tailscale' 'not installed: the board is only reachable on this computer'
	} elseif ($status.BackendState -ne 'Running') {
		Show-Bad 'Tailscale' 'not connected' 'Open Tailscale and sign in'
	} elseif (((& $ts serve status) -join "`n") -notmatch "127\.0\.0\.1:$port\b") {
		Show-Bad 'Shared on tailnet' 'not set up' "Run: tailscale serve --bg $port"
	} elseif ($answers) {
		$url = 'https://' + $status.Self.DNSName.TrimEnd('.')
		$remote = Get-Gate "$url/api/gate"
		if ($remote -is [string]) { Show-Bad 'Shared on tailnet' "$url ($remote)" 'Check MagicDNS and HTTPS Certificates at https://login.tailscale.com/admin/dns' }
		else { Show-Ok 'Shared on tailnet' $url }
	}
}

# --- Play gate ----------------------------------------------------------------
Write-Host "`nPlay gate" -ForegroundColor Cyan
$task = Get-ScheduledTask 'Bulletin Board play gate' -ErrorAction SilentlyContinue
if (-not $task) { Show-Bad 'Sign-in task' 'not installed' 'Run the Bulletin Board installer again' }
elseif ($task.State -ne 'Running') { Show-Bad 'Sign-in task' "not running ($("$($task.State)".ToLower()))" 'Sign out and in again, or run the installer again' }
else { Show-Ok 'Sign-in task' 'running' }
if ($answers) {
	$n = @($gate.blocking).Count
	Show-Info 'Games' $(if ($gate.locked) { "LOCKED: $n task$(if ($n -ne 1) { 's' }) to finish" } else { 'unlocked' })
}
$log = Join-Path $folder 'data\gate.log'
if (Test-Path $log) {
	Write-Host "         Recent log ($log):" -ForegroundColor DarkGray
	Get-Content $log -Tail $LogLines -Encoding UTF8 | ForEach-Object { Write-Host "         $_" -ForegroundColor DarkGray }
}

Write-Host ''
if ($problems) { Write-Host "$problems problem$(if ($problems -ne 1) { 's' }) found." -ForegroundColor Red; exit 1 }
Write-Host 'All good.' -ForegroundColor Green
