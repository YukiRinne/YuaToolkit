[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$Installer
)

$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$originalLocation = Get-Location
$stagingDir = $null
$previousHttpProxy = $env:HTTP_PROXY
$previousHttpsProxy = $env:HTTPS_PROXY

function Get-ReleaseSha256([string]$Path) {
    $stream = [System.IO.File]::OpenRead($Path)
    $hasher = [System.Security.Cryptography.SHA256]::Create()
    try {
        return [BitConverter]::ToString($hasher.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
    } finally {
        $hasher.Dispose()
        $stream.Dispose()
    }
}

try {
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

    $metadataText = (& cargo metadata --format-version 1 --no-deps --locked --manifest-path src-tauri/Cargo.toml) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Unable to resolve Cargo build output.' }
    $metadata = $metadataText | ConvertFrom-Json
    $binaryDir = Join-Path $metadata.target_directory 'release'
    $exePath = Join-Path $binaryDir ($config.package.productName + '.exe')

    if (-not $SkipBuild) {
        if ($Installer) {
            & npm.cmd run tauri -- build --ci -- --locked
        } else {
            & npm.cmd run tauri -- build --ci --bundles none -- --locked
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
    if ($exeVersion -and $exeVersion -ne $version) {
        throw "Release executable version $exeVersion differs from $version"
    }

    $builtAt = [DateTimeOffset]::UtcNow.ToOffset([TimeSpan]::FromHours(8))
    $releaseRoot = Join-Path $projectRoot 'Release'
    $releaseName = "v$version"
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
    $portableDir = Join-Path $stagingDir $portableName
    New-Item -ItemType Directory -Path $portableDir | Out-Null
    $portableExe = Join-Path $portableDir 'YuaToolkit.exe'
    Copy-Item -LiteralPath $exePath -Destination $portableExe
    Copy-Item -LiteralPath (Join-Path $projectRoot 'tools') -Destination (Join-Path $portableDir 'tools') -Recurse
    Copy-Item -LiteralPath (Join-Path $projectRoot 'public/third-party-notices') -Destination (Join-Path $portableDir 'third-party-notices') -Recurse
    $portableReadme = @"
YuaToolkit $version - Windows $architecture

Run YuaToolkit.exe from this folder. Keep the tools folder beside it.
Game library: import EXE files or folders, match Bangumi/VNDB metadata, collect covers,
translate supported tags offline, and track play sessions in the calendar.
Use the game library's More menu to export or restore a .yuagames backup.
Game data is stored separately in the application data directory, with a writable fallback.
Bundled tools: YuaExtract, GARbro-Mod, AssetStudio (Chinese localization, .NET 8 default).
The remaining six manifests are examples; their executables must be supplied separately.
AssetStudio requires .NET 8 Desktop Runtime. GARbro-Mod requires .NET Framework 4.7.2 or newer.
Add or update tool folders and use the rescan button to refresh the list.
The Microsoft WebView2 Runtime is required to run the desktop application.
Third-party data and source notices are included in third-party-notices.
"@
    Set-Content -LiteralPath (Join-Path $portableDir 'README.txt') -Value $portableReadme -Encoding UTF8

    $sourceHash = Get-ReleaseSha256 $exePath
    if ((Get-ReleaseSha256 $portableExe) -ne $sourceHash) {
        throw 'The copied executable does not match the Release build.'
    }

    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zipPath = Join-Path $stagingDir "$portableName.zip"
    $archive = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in Get-ChildItem -LiteralPath $portableDir -Recurse -File) {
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
        if (-not $archive.GetEntry("$portableName/YuaToolkit.exe")) {
            throw 'The portable ZIP is missing its executable.'
        }
        if (-not $archive.GetEntry("$portableName/third-party-notices/VNDBTranslatorLib.LICENSE.txt")) {
            throw 'The portable ZIP is missing the tag dictionary license.'
        }
        $manifestCount = @(Get-ChildItem -LiteralPath (Join-Path $portableDir 'tools') -Filter tool.json -Recurse -File).Count
        $zipManifestCount = @($archive.Entries | Where-Object { $_.FullName -match '/tools/[^/]+/tool\.json$' }).Count
        if ($manifestCount -ne $zipManifestCount) { throw 'The portable ZIP has incomplete tool manifests.' }
    } finally {
        $archive.Dispose()
    }

    $installers = @()
    $bundleDir = Join-Path $binaryDir 'bundle'
    if ($Installer -and (Test-Path -LiteralPath $bundleDir)) {
        $installers = @(Get-ChildItem -LiteralPath $bundleDir -Recurse -File |
            Where-Object { $_.Extension -in '.msi', '.exe' -and $_.Name.Contains($version) })
        foreach ($installer in $installers) {
            Copy-Item -LiteralPath $installer.FullName -Destination $stagingDir
        }
    }
    if ($Installer -and $installers.Count -eq 0) {
        throw 'An installer was requested, but no matching installer was generated.'
    }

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
        toolManifests = $manifestCount
        artifacts = $artifacts
    }
    $releaseInfo | ConvertTo-Json -Depth 6 |
        Set-Content -LiteralPath (Join-Path $stagingDir 'release-info.json') -Encoding UTF8
    $artifacts | ForEach-Object { "$($_.sha256)  $($_.file)" } |
        Set-Content -LiteralPath (Join-Path $stagingDir 'SHA256SUMS.txt') -Encoding ASCII

    Move-Item -LiteralPath $stagingDir -Destination $destination
    $stagingDir = $null
    Write-Output "Release archived: $destination"
    Get-ChildItem -LiteralPath $destination | Select-Object Name, Length
} finally {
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
