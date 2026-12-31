[CmdletBinding()]
param([switch]$Offline, [switch]$TestUI, [switch]$Preview)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    foreach ($directory in 'tmp','dist','archive') {
        $null = New-Item -ItemType Directory -Force -Path $directory
    }
    # The GNU linker requires an ASCII path to its libraries on some Windows installations.
    $local = (Get-Item -LiteralPath 'tmp').FullName
    $aliasPath = Join-Path $env:TEMP 'lp-build'
    if ((Test-Path -LiteralPath $aliasPath) -and (Get-Item -LiteralPath $aliasPath).Target -eq $local) {
        $local = $aliasPath
    }
    if (Test-Path -LiteralPath "$local\cargo\bin\cargo.exe") {
        $env:CARGO_HOME = "$local\cargo"
        $env:RUSTUP_HOME = "$local\rustup"
        $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
        $sysroot = "$env:RUSTUP_HOME\toolchains\stable-x86_64-pc-windows-gnu"
        if ((Test-Path -LiteralPath $sysroot) -and !$env:RUSTFLAGS) {
            $env:RUSTFLAGS = "--sysroot=$sysroot"
        }
    }
    if (!$env:CARGO_TARGET_DIR) {
        $env:CARGO_TARGET_DIR = if ($PWD.Path -match '[^\x00-\x7F]') {
            Join-Path $env:TEMP 'lp-rust-target'
        } else { Join-Path $PWD.Path 'tmp\target' }
    }
    if (!$env:RC_EXE) {
        $rc = Get-Item -Path 'tmp\sdk\bin\*\x64\rc.exe' -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1
        if ($rc) { $env:RC_EXE = $rc.FullName }
    }
    $wix = if ($env:WIX_EXE) { $env:WIX_EXE } elseif (Test-Path 'tmp\wix\tools\net472\x64\wix.exe') {
        (Get-Item 'tmp\wix\tools\net472\x64\wix.exe').FullName
    } else { (Get-Command wix.exe).Source }
    # Keep local Windows account paths out of Rust diagnostics in public builds.
    if ($env:USERPROFILE -and !$env:CARGO_ENCODED_RUSTFLAGS) {
        $flagsForRust = @($env:RUSTFLAGS -split ' ' | Where-Object { $_ })
        $flagsForRust += "--remap-path-prefix=$env:USERPROFILE=build"
        $env:CARGO_ENCODED_RUSTFLAGS = $flagsForRust -join [char]31
    }
    $flags = @('--locked')
    if ($Offline) { $flags += '--offline' }
    cargo fmt --check
    if ($LASTEXITCODE) {throw 'Formatting check failed'}
    # The GNU build loads the Microsoft loader next to the executable.
    $metadata = cargo metadata @flags --filter-platform x86_64-pc-windows-gnu --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) {throw 'Cannot resolve the WebView2 loader'}
    $manifest = ($metadata.packages | Where-Object name -eq 'webview2-com-sys').manifest_path
    $source = Join-Path (Split-Path $manifest) 'x64\WebView2Loader.dll'
    $release = Join-Path $env:CARGO_TARGET_DIR 'release'
    $null = New-Item -ItemType Directory -Force -Path $release
    $loader = Join-Path $release 'WebView2Loader.dll'
    Copy-Item -LiteralPath $source -Destination $loader
    $previousPath = $env:PATH
    $env:PATH = "$release;$env:PATH"
    cargo test @flags
    if ($LASTEXITCODE) {throw 'Unit tests failed'}
    if ($TestUI) {
        cargo test @flags hidden_dashboard -- --ignored
        if ($LASTEXITCODE) {throw 'Dashboard integration test failed'}
    }
    $exe = Join-Path $release 'laptop-power.exe'
    if ($Preview) {
        cargo build --release @flags --features preview
        if ($LASTEXITCODE) {throw 'Preview build failed'}
        $out = New-Item -ItemType Directory -Force -Path 'tmp\ui-preview'
        Copy-Item -LiteralPath $exe -Destination (Join-Path $out 'LaptopPower-Preview.exe')
        Copy-Item -LiteralPath $loader,'docs\User Guide.txt','THIRD-PARTY-NOTICES.txt' -Destination $out
        Get-ChildItem -LiteralPath $out
        return
    }
    cargo build --release @flags
    if ($LASTEXITCODE) {throw 'Build failed'}
    $version = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
    $msi = "LaptopPower-$version-x64.msi"
    & $wix build 'installer\LaptopPower.wxs' -arch x64 -d "AppExe=$exe" -d "WebLoader=$loader" -intermediateFolder 'tmp\wix-obj' -pdb 'tmp\LaptopPower.wixpdb' -o "tmp\$msi"
    if ($LASTEXITCODE) {throw 'MSI build failed'}
    & $wix msi decompile "tmp\$msi" -o 'tmp\msi-test.wxs' -x 'tmp\msi-check'
    if ($LASTEXITCODE) {throw 'MSI verification failed'}
    if ((Get-FileHash $exe).Hash -ne (Get-FileHash 'tmp\msi-check\File\PowerExe').Hash) {
        throw 'The packaged executable differs from the release build'
    }
    if ((Get-FileHash 'docs\User Guide.txt').Hash -ne (Get-FileHash 'tmp\msi-check\File\UserGuide').Hash) {
        throw 'User guide verification failed'
    }
    if ((Get-FileHash $source).Hash -ne (Get-FileHash 'tmp\msi-check\File\WebLoader').Hash) {
        throw 'WebView2 loader verification failed'
    }
    [xml]$package = Get-Content 'tmp\msi-test.wxs' -Encoding UTF8 -Raw
    if ($package.Wix.Package.Version -ne $version) {throw 'Version mismatch'}
    Copy-Item -LiteralPath "tmp\$msi" -Destination "dist\$msi"
    $hash = (Get-FileHash -LiteralPath "dist\$msi").Hash
    if ($hash -ne (Get-FileHash -LiteralPath "tmp\$msi").Hash) {throw 'MSI copy failed'}
    "$hash  $msi" | Set-Content -LiteralPath "dist\$msi.sha256" -Encoding ASCII
    Get-Item -LiteralPath "dist\$msi" | Select-Object FullName,Length
} finally {
    if ($previousPath) { $env:PATH = $previousPath }
    Pop-Location
}
