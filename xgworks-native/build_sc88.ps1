# XGWorks NextGen with the Sound Canvas module (88emu, GPLv3) - Windows.
#
# Needs: Visual Studio Build Tools (C++), CMake + Ninja (e.g. `py -m pip install --user cmake ninja`),
# Rust, git. The 88emu source (gearmulator) goes to ..\_sc88\gearmulator.
#
#   powershell -ExecutionPolicy Bypass -File build_sc88.ps1
#
# The result: target\release\xgworks-native.exe. Put the ROM images into a folder and choose it in
# Preferences (or use 88emuPlayer's: Documents\The Usual Suspects\88emuPlayer).

$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Join-Path $here '..\_sc88'
$src  = Join-Path $root 'gearmulator'
$bld  = Join-Path $root 'build'

if (-not (Test-Path $src)) {
    New-Item -ItemType Directory -Force $root | Out-Null
    git clone --depth 1 https://github.com/dsp56300/gearmulator.git $src
    git -C $src submodule update --init --depth 1 source/cpu/dsp56300
}

# the MSVC environment (x64)
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {
    if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path "env:$($matches[1])" -Value $matches[2] }
}

$off = 'OSIRUS','OSTIRUS','VAVRA','XENIA','NODALRED2X','JE8086' | ForEach-Object { "-Dgearmulator_SYNTH_$_=OFF" }
cmake -S $src -B $bld -G Ninja -DCMAKE_BUILD_TYPE=Release `
    -Dgearmulator_BUILD_JUCEPLUGIN=OFF -Dgearmulator_BUILD_JUCEPLUGIN_CLAP=OFF `
    -Dgearmulator_SYNTH_88EMU=ON -Dgearmulator_COMPONENT_DSPBRIDGE=OFF `
    -Dgearmulator_BUILD_INSTALLER=OFF -DBUILD_TESTING=OFF @off
if ($LASTEXITCODE) { throw 'cmake configure failed' }
cmake --build $bld --target 88lib
if ($LASTEXITCODE) { throw '88lib build failed' }

# gearmulator links the C runtime statically (/MT); Rust has to do the same
$env:EMU88_LIB_DIR = (Resolve-Path $bld).Path
$env:RUSTFLAGS = '-C target-feature=+crt-static'
Push-Location $here
cargo build --release --features sc88
$rc = $LASTEXITCODE
Pop-Location
if ($rc) { throw 'cargo build failed' }
Write-Host "Done: $here\target\release\xgworks-native.exe"
