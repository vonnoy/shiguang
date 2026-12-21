# 注册当前用户的登录自启计划任务（只创建任务，不会立即启动程序）；卸载见 uninstall-autostart.ps1
param(
  [string]$TaskName = "Shiguang",
  [string]$ExePath = (Join-Path $PSScriptRoot "..\shiguang.exe")
)
$ErrorActionPreference = "Stop"
$exe = (Resolve-Path $ExePath).Path
$dir = Split-Path -Parent $exe
$action = New-ScheduledTaskAction -Execute $exe -WorkingDirectory $dir
$trigger = New-ScheduledTaskTrigger -AtLogOn
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger -Settings $settings -Force | Out-Null
Write-Host "已注册登录自启任务：$TaskName -> $exe（撤销运行 tools/uninstall-autostart.ps1）" -ForegroundColor Green
