# Windows 一键编译 Linux x86_64 静态二进制（内置最新 Vue 前端）
param(
    [switch]$SkipFrontend
)

$ErrorActionPreference = "Stop"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

$RootDir = Split-Path -Parent $PSScriptRoot
$FrontendDir = Join-Path $RootDir "frontned"

if (-not $SkipFrontend) {
    Write-Host ">>> 1/3 构建 Vue 3 前端..." -ForegroundColor Cyan
    Push-Location $FrontendDir
    npm run build
    Pop-Location
}

Write-Host ">>> 2/3 检查 Linux x86_64 musl 目标与 cargo-zigbuild..." -ForegroundColor Cyan
$ZigDir = python -c "import ziglang, os; print(os.path.dirname(ziglang.__file__))" 2>$null
if ($ZigDir) { $env:PATH = "$ZigDir;$env:PATH" }
$env:PATH = "$env:APPDATA\Python\Python314\Scripts;$env:USERPROFILE\.cargo\bin;$env:PATH"
rustup target add x86_64-unknown-linux-musl
if (-not (Get-Command cargo-zigbuild -ErrorAction SilentlyContinue)) {
    Write-Host "未检测到 cargo-zigbuild，请先安装 ziglang 与 cargo-zigbuild：" -ForegroundColor Yellow
    Write-Host "  python -m pip install --user ziglang"
    Write-Host "  cargo install --locked cargo-zigbuild"
    exit 1
}

Write-Host ">>> 3/3 交叉编译 Linux x86_64 静态二进制..." -ForegroundColor Cyan
Push-Location $PSScriptRoot
cargo zigbuild --release --target x86_64-unknown-linux-musl
Pop-Location

$OutBin = Join-Path $PSScriptRoot "target\x86_64-unknown-linux-musl\release\nasmusic"
Write-Host ""
Write-Host "✅ 构建成功！Linux x64 单二进制产物路径：" -ForegroundColor Green
Write-Host "   $OutBin"
Write-Host "   直接上传到 Linux 服务器 chmod +x nasmusic && ./nasmusic 即可运行！"
