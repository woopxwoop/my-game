# Used by the installer (as administrator) to run the play gate at sign-in. The gate has
# to run as administrator to close games that do. This only works safely from a folder
# that needs administrator rights to change, such as Program Files.
param([Parameter(Mandatory)][ValidateSet('Install', 'Stop', 'Remove')][string]$Action)
$ErrorActionPreference = 'Stop'
$name = 'Bulletin Board play gate'

function Stop-Gate {
	Stop-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
	Get-Process board-gate -ErrorAction SilentlyContinue | Stop-Process -Force
	Start-Sleep -Seconds 1 # let Windows release the file
}

Stop-Gate
if ($Action -eq 'Remove') {
	Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
}
if ($Action -eq 'Install') {
	$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
	# The app's folder, holding .env. See board_folder() in the app.
	$folder = Join-Path $env:APPDATA 'app.bulletin-board.desktop'
	$gate = @{
		Action    = New-ScheduledTaskAction -Execute (Join-Path $PSScriptRoot 'board-gate.exe') -Argument "`"$folder`""
		Trigger   = New-ScheduledTaskTrigger -AtLogOn -User $user
		Principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest
		Settings  = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
			-ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) `
			-MultipleInstances IgnoreNew -StartWhenAvailable
	}
	Register-ScheduledTask -TaskName $name @gate -Force | Out-Null
	Start-ScheduledTask -TaskName $name
}
