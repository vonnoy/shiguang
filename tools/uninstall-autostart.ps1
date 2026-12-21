# 移除 install-autostart.ps1 注册的登录自启计划任务
param([string]$TaskName = "Shiguang")
$ErrorActionPreference = "Stop"
Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false
Write-Host "已移除自启任务：$TaskName" -ForegroundColor Green
