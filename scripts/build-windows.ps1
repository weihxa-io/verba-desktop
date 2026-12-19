# Windows 打包：不签名（接受 SmartScreen 提示），产出 NSIS 安装包与便携 zip。
# 用法：pwsh scripts/build-windows.ps1
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

npm run tauri build

Write-Host ""
Write-Host "产物位于 src-tauri\target\release\bundle\nsis\ 与 ...\msi\"
Write-Host "Windows 未签名，首次运行会有 SmartScreen 提示，选择“仍要运行”。"
