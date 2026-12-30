# 统一质量检查：Rust 格式 / clippy / 测试 + 前端单测 / 构建
$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# cargo test 会通过 ts-rs 重新生成前端类型；有差异说明需要把生成的 TS 一并提交
$generatedDrift = git status --porcelain -- web/src/api/types/generated
if ($generatedDrift) {
  Write-Error "前端类型与 Rust 模型不一致，请提交 web/src/api/types/generated：`n$generatedDrift"
  exit 1
}
Push-Location web
try {
  npm test
  npm run build
} finally {
  Pop-Location
}
Write-Host "全部检查通过" -ForegroundColor Green
