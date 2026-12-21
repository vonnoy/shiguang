# 统一质量检查：Rust 格式 / clippy / 测试 + 前端单测 / 构建
$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
Push-Location web
try {
  npm test
  npm run build
} finally {
  Pop-Location
}
Write-Host "全部检查通过" -ForegroundColor Green
