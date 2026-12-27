# Run in PowerShell 7 on Windows x64.
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
cargo fmt --check
if ($LASTEXITCODE) { throw 'cargo fmt failed' }
cargo test --locked
if ($LASTEXITCODE) { throw 'cargo test failed' }
cargo build --locked --release
if ($LASTEXITCODE) { throw 'cargo build failed' }
$version = (Get-Content Cargo.toml | Select-String '^version = "([^"]+)"').Matches[0].Groups[1].Value
$exe = Get-Item target\release\NotchGlide.exe
if ($exe.VersionInfo.ProductVersion -ne $version) { throw 'Update assets/app.rc to match Cargo.toml' }
$name = "NotchGlide-$version-windows-x64.zip"
$stage = Join-Path $PWD ("target\bundle-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item -LiteralPath $exe.FullName, 'THIRD-PARTY-NOTICES.txt','START-HERE.txt' -Destination $stage
if (Test-Path -LiteralPath LICENSE) { Copy-Item -LiteralPath LICENSE -Destination $stage }
foreach ($file in 'README.md','README.es.md') {
    $s = Get-Content -LiteralPath $file -Raw -Encoding utf8
    $s = $s -replace '(?m)^!\[.*?\]\(assets/.+?\)\r?\n','' -replace '\[src/filter.rs\]\(src/filter.rs\)','src/filter.rs'
    Set-Content -LiteralPath (Join-Path $stage $file) -Value $s.TrimStart() -Encoding utf8
}
$dest = Join-Path $PWD "target\$name"
Compress-Archive -Path "$stage\*" -DestinationPath $dest -Force
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $dest).Hash.ToLowerInvariant()
Set-Content -LiteralPath "$dest.sha256" -Value "$hash  $name" -Encoding ascii
Write-Output "$name  $hash"
