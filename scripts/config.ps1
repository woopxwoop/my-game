# Shared by install.ps1 and status.ps1: reads settings from the repo's .env.
# Dot-source it:  . "$PSScriptRoot\config.ps1"

$Repo = Split-Path -Parent $PSScriptRoot
$EnvFile = Join-Path $Repo '.env'
$DefaultPort = 7531 # keep in sync with vite.config.ts and scripts/gate-watcher.ts

# KEY=VALUE lines from .env as a hashtable. Comments and blank lines are skipped;
# surrounding quotes are removed.
function Read-DotEnv {
	$values = @{}
	if (Test-Path $EnvFile) {
		foreach ($line in Get-Content $EnvFile) {
			if ($line -match '^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*?)\s*$') {
				$values[$Matches[1]] = $Matches[2] -replace '^"(.*)"$', '$1' -replace "^'(.*)'$", '$1'
			}
		}
	}
	return $values
}

# Sets (or adds) KEY=VALUE in .env, leaving other lines as they are.
function Set-DotEnv($key, $value) {
	$lines = @(if (Test-Path $EnvFile) { Get-Content $EnvFile | Where-Object { $_ -notmatch "^\s*$key\s*=" } })
	$lines += "$key=$value"
	Write-DotEnv $lines
}

# Writes .env as UTF-8 *without* a byte-order mark. Windows PowerShell's
# `-Encoding utf8` adds one, and Node then can't find the first setting.
function Write-DotEnv([string[]]$lines) {
	[IO.File]::WriteAllLines($EnvFile, $lines, (New-Object Text.UTF8Encoding $false))
}

$Settings = Read-DotEnv
$Port = if ($Settings.PORT -match '^\d+$') { [int]$Settings.PORT } else { $DefaultPort }
