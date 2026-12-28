# Shows whether the board and the play gate are running on this computer, and
# whether the board is reachable over Tailscale. Changes nothing.
#
#   powershell -ExecutionPolicy Bypass -File scripts\status.ps1      (or: pnpm status)
param([int]$LogLines = 3)
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\config.ps1" # $Repo, $Port, $Settings
$problems = 0

function Show-Ok($label, $detail) { Write-Host '  OK   ' -ForegroundColor Green -NoNewline; Write-Host "$label  $detail" }
function Show-Bad($label, $detail, $fix) {
	Write-Host '  FAIL ' -ForegroundColor Red -NoNewline; Write-Host "$label  $detail"
	if ($fix) { Write-Host "         -> $fix" -ForegroundColor DarkGray }
	$script:problems++
}
function Show-Info($label, $detail) { Write-Host '  --   ' -ForegroundColor DarkGray -NoNewline; Write-Host "$label  $detail" }

function Get-Gate($url) {
	try {
		$r = Invoke-WebRequest $url -UseBasicParsing -TimeoutSec 15
		return ($r.Content | ConvertFrom-Json)
	} catch { return $_.Exception.Message }
}
function Get-TaskState($name) {
	$t = Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
	if ($t) { return [string]$t.State } else { return $null }
}
function Show-Log($file) {
	$path = Join-Path $Repo "data\$file"
	if (Test-Path $path) { Get-Content $path -Tail $LogLines | ForEach-Object { Write-Host "         $_" -ForegroundColor DarkGray } }
}

$reinstall = 'powershell -ExecutionPolicy Bypass -File scripts\install.ps1'
$gateUrl = $Settings.GATE_URL
$boardState = Get-TaskState 'Bulletin Board server'
$isBoardHost = $boardState -or -not $gateUrl

# --- Board (host only) ------------------------------------------------------
if ($isBoardHost) {
	Write-Host "`nBoard (this computer hosts it)" -ForegroundColor Cyan
	if ($boardState -eq 'Running') { Show-Ok 'Sign-in task' 'running' }
	elseif ($boardState) { Show-Bad 'Sign-in task' "not running ($($boardState.ToLower()))" "Start-ScheduledTask 'Bulletin Board server', or re-run: $reinstall" }
	else { Show-Bad 'Sign-in task' 'not installed' "Run: $reinstall" }

	$local = Get-Gate "http://127.0.0.1:$Port/api/gate"
	if ($local -is [string]) {
		Show-Bad 'Responding' "nothing on port $Port ($local)" 'See data\board.log below'
		Show-Log 'board.log'
	} else { Show-Ok 'Responding' "http://localhost:$Port" }

	$ts = (Get-Command tailscale -ErrorAction SilentlyContinue).Source
	if (-not $ts -and (Test-Path 'C:\Program Files\Tailscale\tailscale.exe')) { $ts = 'C:\Program Files\Tailscale\tailscale.exe' }
	if (-not $ts) {
		Show-Info 'Tailscale' 'not installed: the board is only reachable on this computer'
	} else {
		$status = & $ts status --json 2>$null | ConvertFrom-Json
		if (-not $status -or $status.BackendState -ne 'Running') {
			Show-Bad 'Tailscale' 'not connected' 'Open Tailscale and sign in'
		} else {
			$serve = (& $ts serve status 2>&1) -join "`n"
			$url = 'https://' + $status.Self.DNSName.TrimEnd('.')
			if ($serve -notmatch "127\.0\.0\.1:$Port") {
				Show-Bad 'Shared on tailnet' 'tailscale serve is not set up' "Re-run: $reinstall"
			} else {
				$remote = Get-Gate "$url/api/gate"
				if ($local -is [string]) { Show-Bad 'Shared on tailnet' "$url (set up, but there's no board running for it to forward to)" 'Fix "Responding" above first' }
				elseif ($remote -is [string]) { Show-Bad 'Shared on tailnet' "$url ($remote)" 'Check MagicDNS and HTTPS Certificates at https://login.tailscale.com/admin/dns' }
				else { Show-Ok 'Shared on tailnet' $url }
			}
		}
	}
}

# --- Play gate ----------------------------------------------------------------
Write-Host "`nPlay gate" -ForegroundColor Cyan
$gateState = Get-TaskState 'Bulletin Board gate watcher'
$askUrl = if ($gateUrl) { $gateUrl } else { "http://localhost:$Port/api/gate" }
if (-not $gateState) {
	Show-Info 'Sign-in task' 'not installed on this computer'
} else {
	if ($gateState -eq 'Running') { Show-Ok 'Sign-in task' 'running' }
	else { Show-Bad 'Sign-in task' "not running ($($gateState.ToLower()))" "Start-ScheduledTask 'Bulletin Board gate watcher', or re-run the install command" }

	$gate = Get-Gate $askUrl
	if ($gate -is [string]) {
		Show-Bad 'Board reachable' "$askUrl ($gate)" 'Is the host on and on Tailscale? Until it is, games stay unlocked.'
	} else {
		Show-Ok 'Board reachable' $askUrl
		$n = @($gate.blocking).Count
		if ($gate.locked) { Show-Info 'Games' "LOCKED: $n task$(if ($n -ne 1) { 's' }) to finish" }
		else { Show-Info 'Games' 'unlocked' }
	}
	Write-Host '         Recent log:' -ForegroundColor DarkGray
	Show-Log 'gate-watcher.log'
}

Write-Host ''
if ($problems) { Write-Host "$problems problem$(if ($problems -ne 1) { 's' }) found." -ForegroundColor Red; exit 1 }
Write-Host 'All good.' -ForegroundColor Green
