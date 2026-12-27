$ErrorActionPreference = 'SilentlyContinue'
# 移除开机自启计划任务需要管理员权限，非管理员时自动提权重启卸载脚本
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  Start-Process 'powershell.exe' -Verb RunAs -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', ('"' + $PSCommandPath + '"'))
  exit
}
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path
$log = Join-Path $env:TEMP 'Minima_uninstall.log'
function Write-UninstallLog([string]$msg) {
  Add-Content -LiteralPath $log -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $msg) -Encoding UTF8
}

Write-UninstallLog "开始卸载：$dir"
Get-Process -Name 'Minima' | Stop-Process -Force
try { Wait-Process -Name 'Minima' -Timeout 5 -ErrorAction SilentlyContinue } catch {}

# 快捷方式
Remove-Item (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Minima.lnk') -Force
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Minima.lnk') -Force

# 开机自启：登录计划任务 + 兼容旧版本写入的 Run 键
Unregister-ScheduledTask -TaskName 'Minima' -Confirm:$false -ErrorAction SilentlyContinue
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Minima' -Force
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'NexusControl' -Force
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'MinimaDisabled__Minima' -Force
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'NexusDisabled__Minima' -Force

# 卸载信息
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Minima' -Recurse -Force

# 用户数据（配置、规则、备份库、更新缓存）
Remove-Item (Join-Path $env:LOCALAPPDATA 'Minima') -Recurse -Force
Remove-Item (Join-Path $env:LOCALAPPDATA 'NexusControl') -Recurse -Force

# 安装目录可能仍被当前 PowerShell 占用，交由后台进程循环重试删除
Set-Location $env:TEMP
$escaped = $dir.Replace("'", "''")
Start-Process 'powershell.exe' -WindowStyle Hidden -ArgumentList @(
  '-NoProfile',
  '-Command',
  "for (`$i=0; `$i -lt 24; `$i++) { Start-Sleep -Milliseconds 500; if (Test-Path -LiteralPath '$escaped') { Remove-Item -LiteralPath '$escaped' -Recurse -Force -ErrorAction SilentlyContinue } else { break } }"
)
Write-UninstallLog "清理完成"
