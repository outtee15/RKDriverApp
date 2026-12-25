# Builds target\dist\release\rk-driver-setup.exe, the file offered for download.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    New-Item -ItemType Directory -Force target\dist | Out-Null
    # Keeps this PC's folder names out of the exe.
    $flags = @(@($root, 'rk-driver'), @("$env:USERPROFILE\.cargo\registry\src", 'crates'), @($env:USERPROFILE, 'home')) |
        ForEach-Object { "'--remap-path-prefix=$($_[0])=$($_[1])'" }
    [IO.File]::WriteAllText("$root\target\dist\paths.toml", "[target.x86_64-pc-windows-msvc]`nrustflags = [$($flags -join ', ')]`n")
    $common = 'build', '--release', '--locked', '--target-dir', 'target/dist', '--config', 'target/dist/paths.toml'
    cargo @common -p rk-driver
    if ($LASTEXITCODE) { throw 'The app did not build.' }
    $env:RK_APP_EXE = "$root\target\dist\release\rk-driver.exe"
    cargo @common -p rk-driver-setup
    if ($LASTEXITCODE) { throw 'The setup program did not build.' }
    Get-Item target\dist\release\rk-driver-setup.exe
} finally {
    $env:RK_APP_EXE = $null
    Pop-Location
}
