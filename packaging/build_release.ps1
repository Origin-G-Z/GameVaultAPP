# Run from a Windows x64 checkout. Credentials are not required for this step.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)

if (-not (Get-Command rc.exe -ErrorAction SilentlyContinue)) {
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $rc = Get-ChildItem -Path "$kits\10.*\x64\rc.exe" |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
    if (-not $rc) { throw 'Windows SDK x64 rc.exe is required for GameVault version resources.' }
    $env:Path = "$($rc.DirectoryName);$env:Path"
}

$version = python packaging/release.py version
$target = 'x86_64-pc-windows-msvc'
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
$env:CARGO_TARGET_DIR = Join-Path $PWD 'target\static'

python -B -m unittest discover -s packaging -p 'test_*.py'
node --test tests/*.test.cjs
cargo test --target $target --release --locked
cargo build --target $target --release --locked

$exe = Get-Item -LiteralPath "$env:CARGO_TARGET_DIR\$target\release\gamevault.exe"
$info = $exe.VersionInfo
if ($info.ProductName -cne 'GameVault' -or $info.ProductVersion -cne $version -or
    $info.FileVersion -cne "$version.0" -or $exe.Length -gt 96MB) {
    throw "Unexpected executable metadata or size. Check the Windows SDK and Cargo version ($version)."
}
python packaging/build_msi.py
Copy-Item -LiteralPath $exe.FullName -Destination "dist\GameVault-$version-x64.exe" -Force
python packaging/release.py checksums
