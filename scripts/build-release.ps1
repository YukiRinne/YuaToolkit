[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$Installer,
    [switch]$Full,
    [string]$ToolManifest
)

$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$originalLocation = Get-Location
$stagingDir = $null
$previousPublic = $env:YUA_RELEASE_PUBLIC
$previousTarget = $env:CARGO_TARGET_DIR
$previousHttpProxy = $env:HTTP_PROXY
$previousHttpsProxy = $env:HTTPS_PROXY

function Get-ReleaseSha256([string]$Path) {
    Get-StreamSha256 ([System.IO.File]::OpenRead($Path))
}

function Get-StreamSha256([System.IO.Stream]$Stream) {
    $hasher = [System.Security.Cryptography.SHA256]::Create()
    try {
        return [BitConverter]::ToString($hasher.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
    } finally {
        $hasher.Dispose()
        $stream.Dispose()
    }
}

try {
    if ($ToolManifest -and -not $Full) { throw '-ToolManifest requires -Full.' }
    if ($SkipBuild -and $Installer) { throw 'Installers require a fresh build with the selected resources.' }
    if ($ToolManifest) { $ToolManifest = (Resolve-Path -LiteralPath $ToolManifest).Path }
    Set-Location -LiteralPath $projectRoot
    if ($Installer -and -not $env:HTTPS_PROXY -and -not $env:HTTP_PROXY) {
        $internetSettings = Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' -ErrorAction SilentlyContinue
        if ($internetSettings.ProxyEnable -eq 1 -and $internetSettings.ProxyServer) {
            $proxyAddress = $internetSettings.ProxyServer
            if ($proxyAddress -match '(?:^|;)https=([^;]+)') {
                $proxyAddress = $matches[1]
            } elseif ($proxyAddress -match '=') {
                $proxyAddress = $null
            }
            if ($proxyAddress) {
                if ($proxyAddress -notmatch '^https?://') { $proxyAddress = 'http://' + $proxyAddress }
                $env:HTTP_PROXY = $proxyAddress
                $env:HTTPS_PROXY = $proxyAddress
            }
        }
    }
    $package = Get-Content -LiteralPath 'package.json' -Raw | ConvertFrom-Json
    $config = Get-Content -LiteralPath 'src-tauri/tauri.conf.json' -Raw | ConvertFrom-Json
    $cargoText = Get-Content -LiteralPath 'src-tauri/Cargo.toml' -Raw
    $cargoVersion = [regex]::Match($cargoText, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
    $cargoName = [regex]::Match($cargoText, '(?m)^name\s*=\s*"([^"]+)"').Groups[1].Value
    $version = $package.version
    if ($version -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$') {
        throw "Invalid package version: $version"
    }
    if ($version -ne $config.package.version -or $version -ne $cargoVersion) {
        throw 'package.json, Cargo.toml and tauri.conf.json must have the same version.'
    }

    $rustInfo = (& rustc -vV) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Unable to read the Rust target.' }
    $target = [regex]::Match($rustInfo, '(?m)^host:\s*(.+)$').Groups[1].Value.Trim()
    $architecture = switch -Regex ($target) {
        '^x86_64-pc-windows-' { 'x64'; break }
        '^aarch64-pc-windows-' { 'arm64'; break }
        '^i686-pc-windows-' { 'x86'; break }
        default { throw "This release script requires a Windows Rust host, found $target" }
    }

    # WiX templates interpolate the executable and icon paths into XML verbatim.
    if ($Installer -and "$projectRoot$previousTarget".Contains('&')) {
        $projectKey = Get-StreamSha256 ([IO.MemoryStream]::new([Text.Encoding]::UTF8.GetBytes($projectRoot)))
        $env:CARGO_TARGET_DIR = Join-Path ([System.IO.Path]::GetTempPath()) ('YuaToolkit-build-' + $projectKey.Substring(0, 12))
    }
    $metadataText = (& cargo metadata --format-version 1 --no-deps --locked --manifest-path src-tauri/Cargo.toml) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Unable to resolve Cargo build output.' }
    $metadata = $metadataText | ConvertFrom-Json
    $binaryDir = Join-Path $metadata.target_directory 'release'
    $exePath = Join-Path $binaryDir ($config.package.productName + '.exe')

    $builtAt = [DateTimeOffset]::UtcNow.ToOffset([TimeSpan]::FromHours(8))
    $releaseRoot = Join-Path $projectRoot 'Release'
    $releaseName = "v$version"
    if ($Full) { $releaseName += '-full' }
    $destination = Join-Path $releaseRoot $releaseName
    if (Test-Path -LiteralPath $destination) {
        $releaseName += '-' + $builtAt.ToString('yyyyMMdd-HHmmss')
        $destination = Join-Path $releaseRoot $releaseName
        if (Test-Path -LiteralPath $destination) {
            $releaseName += '-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
            $destination = Join-Path $releaseRoot $releaseName
        }
    }
    $stagingDir = Join-Path $releaseRoot ('.staging-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stagingDir -Force | Out-Null

    $portableName = "YuaToolkit-$version-windows-$architecture"
    if ($Full) { $portableName += '-full' }
    $portableDir = Join-Path $stagingDir $portableName
    New-Item -ItemType Directory -Path $portableDir | Out-Null
    $override = Join-Path $stagingDir 'tauri.release.json'
    $env:YUA_RELEASE_PUBLIC = Join-Path $stagingDir 'web-public'
    $arguments = @('scripts/distribution.mjs', $portableDir, $env:YUA_RELEASE_PUBLIC, $override, $version, $architecture)
    if ($Full) {
        if (-not $ToolManifest) { $ToolManifest = Join-Path $projectRoot 'packaging/tools.json' }
        $arguments += $ToolManifest
    }
    & node.exe @arguments
    if ($LASTEXITCODE -ne 0) { throw 'Distribution validation failed.' }
    $inventory = Get-Content -LiteralPath (Join-Path $portableDir 'distribution.json') -Encoding UTF8 -Raw | ConvertFrom-Json
    $manifestCount = @($inventory.tools).Count
    $expected = @{}
    foreach ($item in $inventory.files) { $expected[$item.path] = $item.sha256 }
    foreach ($name in @('README.txt', 'distribution.json')) {
        $expected[$name] = Get-ReleaseSha256 (Join-Path $portableDir $name)
    }
    $started = [DateTime]::UtcNow.AddSeconds(-2)
    if (-not $SkipBuild) {
        if ($Installer) {
            & pnpm.cmd exec tauri build --ci --config $override -- --locked
        } else {
            & pnpm.cmd exec tauri build --ci --config $override --bundles none -- --locked
        }
        if ($LASTEXITCODE -ne 0) { throw 'Tauri Release build failed.' }
    }
    if (-not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
        $exePath = Join-Path $binaryDir "$cargoName.exe"
    }
    if (-not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
        throw "Release executable is missing: $exePath"
    }
    $exeVersion = (Get-Item -LiteralPath $exePath).VersionInfo.ProductVersion
    if ($exeVersion -ne $version) {
        throw "Release executable version $exeVersion differs from $version"
    }

    $portableExe = Join-Path $portableDir 'YuaToolkit.exe'
    Copy-Item -LiteralPath $exePath -Destination $portableExe
    $expected['YuaToolkit.exe'] = Get-ReleaseSha256 $exePath
    $sourceHash = $expected['YuaToolkit.exe']
    if ((Get-ReleaseSha256 $portableExe) -ne $sourceHash) {
        throw 'The copied executable does not match the Release build.'
    }

    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zipPath = Join-Path $stagingDir "$portableName.zip"
    $archive = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in Get-ChildItem -LiteralPath $portableDir -Recurse -File -Force | Sort-Object FullName) {
            $relativePath = $file.FullName.Substring($portableDir.Length).TrimStart([char[]]'\/').Replace('\', '/')
            [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, $file.FullName, "$portableName/$relativePath", [System.IO.Compression.CompressionLevel]::Optimal
            ) | Out-Null
        }
    } finally {
        $archive.Dispose()
    }
    $archive = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        if ($archive.Entries.Count -ne $expected.Count) { throw 'Unexpected ZIP file count.' }
        foreach ($name in $expected.Keys) {
            $entry = $archive.GetEntry("$portableName/$name")
            if (-not $entry -or (Get-StreamSha256 ($entry.Open())) -ne $expected[$name]) {
                throw "Missing or changed portable ZIP entry: $name"
            }
        }
    } finally {
        $archive.Dispose()
    }

    $installers = @()
    $bundleDir = Join-Path $binaryDir 'bundle'
    if ($Installer -and (Test-Path -LiteralPath $bundleDir)) {
        $installers = @(Get-ChildItem -LiteralPath $bundleDir -Recurse -File |
            Where-Object { $_.Extension -in '.msi', '.exe' -and $_.Name.Contains($version) -and $_.LastWriteTimeUtc -ge $started })
        foreach ($bundleFile in $installers) {
            Copy-Item -LiteralPath $bundleFile.FullName -Destination $stagingDir
        }
    }
    if ($Installer -and $installers.Count -eq 0) {
        throw 'An installer was requested, but no matching installer was generated.'
    }

    Remove-Item -LiteralPath $override
    $publicPath = (Resolve-Path -LiteralPath $env:YUA_RELEASE_PUBLIC).Path
    if ((Split-Path -Parent $publicPath) -ne $stagingDir -or (Split-Path -Leaf $publicPath) -ne 'web-public') {
        throw 'Unexpected public staging path.'
    }
    Remove-Item -LiteralPath $publicPath -Recurse -Force
    $artifacts = @(Get-ChildItem -LiteralPath $stagingDir -File | ForEach-Object {
        [ordered]@{
            file = $_.Name
            bytes = $_.Length
            sha256 = Get-ReleaseSha256 $_.FullName
        }
    })
    $releaseInfo = [ordered]@{
        version = $version
        builtAt = $builtAt.ToString('o')
        configuration = 'release'
        target = $target
        includesInstaller = [bool]$Installer
        portableFolder = $portableName
        executableSha256 = $sourceHash.ToLowerInvariant()
        edition = $inventory.edition
        toolManifests = $manifestCount
        inventory = $inventory
        artifacts = $artifacts
    }
    $releaseInfo | ConvertTo-Json -Depth 6 |
        Set-Content -LiteralPath (Join-Path $stagingDir 'release-info.json') -Encoding UTF8
    $artifacts | ForEach-Object { "$($_.sha256)  $($_.file)" } |
        Set-Content -LiteralPath (Join-Path $stagingDir 'SHA256SUMS.txt') -Encoding ASCII

    if ((Split-Path -Parent (Resolve-Path -LiteralPath $stagingDir).Path) -ne $releaseRoot -or
        (Split-Path -Parent ([System.IO.Path]::GetFullPath($destination))) -ne $releaseRoot) {
        throw 'Unexpected release location.'
    }
    Move-Item -LiteralPath $stagingDir -Destination $destination
    $stagingDir = $null
    Write-Output "Release archived: $destination"
    Get-ChildItem -LiteralPath $destination | Select-Object Name, Length
} finally {
    $env:YUA_RELEASE_PUBLIC = $previousPublic
    $env:CARGO_TARGET_DIR = $previousTarget
    $env:HTTP_PROXY = $previousHttpProxy
    $env:HTTPS_PROXY = $previousHttpsProxy
    Set-Location -LiteralPath $originalLocation.Path
    if ($stagingDir -and (Test-Path -LiteralPath $stagingDir)) {
        $resolvedStaging = [System.IO.Path]::GetFullPath($stagingDir)
        $resolvedReleaseRoot = [System.IO.Path]::GetFullPath((Join-Path $projectRoot 'Release'))
        if ((Split-Path -Parent $resolvedStaging) -eq $resolvedReleaseRoot -and
            (Split-Path -Leaf $resolvedStaging) -like '.staging-*') {
            Remove-Item -LiteralPath $resolvedStaging -Recurse -Force
        }
    }
}
