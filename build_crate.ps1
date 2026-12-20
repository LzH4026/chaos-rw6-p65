# Build: compile a crate into an insmod-able .ko for RW6 / p65 (thumbv8m.main-none-eabi)
# Usage: powershell -ExecutionPolicy Bypass -File scripts\build_crate.ps1 -Tag mybuild -Features "bglaunchprobe"
param(
    [string]$Crate = ".",
    [string]$Tag = "dev",
    [string]$Features = ""
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$scripts = $PSScriptRoot
$work = (Resolve-Path (Join-Path (Get-Location) $Crate)).Path
$dist = Join-Path $root "dist"
if (-not (Test-Path $dist)) { New-Item -ItemType Directory -Path $dist | Out-Null }

$env:PATH = "$env:USERPROFILE\.cargo\bin;" + $env:PATH
$env:RUSTFLAGS = "-C target-cpu=cortex-m33 -C target-feature=-fpregs"
$env:RUSTUP_TOOLCHAIN = "nightly"
$env:CHAOS_BUILD_DATE = (Get-Date -Format "yyyy-MM-dd HH:mm")

# rust-lld lives inside the toolchain; host triple varies, so walk the tree.
# (Windows PowerShell 5.1 cannot expand wildcards in intermediate path segments.)
$lld = $null
$tcRoot = Join-Path $env:USERPROFILE ".rustup\toolchains"
if (Test-Path $tcRoot) {
    foreach ($tc in (Get-ChildItem $tcRoot -Directory -Filter "nightly-*")) {
        $rl = Join-Path $tc.FullName "lib\rustlib"
        if (-not (Test-Path $rl)) { continue }
        foreach ($triple in (Get-ChildItem $rl -Directory)) {
            $cand = Join-Path $triple.FullName "bin\rust-lld.exe"
            if (Test-Path $cand) { $lld = Get-Item $cand; break }
        }
        if ($lld) { break }
    }
}
if (-not $lld) { throw "rust-lld not found; run: rustup toolchain install nightly" }

Push-Location $work
try {
    if ($Features) {
        & cargo build --release --target thumbv8m.main-none-eabi --features $Features
    } else {
        & cargo build --release --target thumbv8m.main-none-eabi
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo failed" }

    $name = (Select-String -Path "Cargo.toml" -Pattern '^name\s*=\s*"(.+)"').Matches[0].Groups[1].Value
    $lib = "target\thumbv8m.main-none-eabi\release\lib$name.a"
    if (-not (Test-Path $lib)) { throw "missing $lib" }

    & $lld.FullName -flavor gnu -r --gc-sections -u module_main -T "$scripts\merge_sections.ld" -o p65_chaos_build.ko $lib
    if ($LASTEXITCODE -ne 0) { throw "lld link failed" }

    & python -X utf8 "$scripts\fix_ko_layout.py" p65_chaos_build.ko
    if ($LASTEXITCODE -ne 0) { throw "fix_ko_layout failed" }

    & python -X utf8 "$scripts\ko_entry_patch.py" p65_chaos_build.ko
    if ($LASTEXITCODE -ne 0) { throw "ko_entry_patch failed" }

    & python -X utf8 "$scripts\ko_undef.py" p65_chaos_build.ko
    if ($LASTEXITCODE -ne 0) { throw "ko_undef failed" }

    $out = Join-Path $dist ("p65_chaos_" + $Tag + ".ko")
    Copy-Item "p65_chaos_build.ko" $out -Force
    Write-Host ("KO: {0}  {1} bytes" -f $out, (Get-Item "p65_chaos_build.ko").Length)
}
finally { Pop-Location }

