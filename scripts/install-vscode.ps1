#requires -Version 7.0

[CmdletBinding()]
param(
    [string] $CodeCommand = 'code',
    [string] $VsCodeProfile,
    [switch] $PackageOnly,
    [switch] $QarRust
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repository = Split-Path -Parent $PSScriptRoot
$extension = Join-Path $repository $(if ($QarRust) { 'extensions/qar-rust' } else { 'extensions/qar' })
$manifestFile = Join-Path $extension 'package.json'
$manifest = Get-Content -LiteralPath $manifestFile -Raw | ConvertFrom-Json
$extensionId = "$($manifest.publisher).$($manifest.name)"
$pairedExtension = Join-Path $repository $(if ($QarRust) { 'extensions/qar' } else { 'extensions/qar-rust' })
$pairedManifest = Get-Content -LiteralPath (Join-Path $pairedExtension 'package.json') -Raw | ConvertFrom-Json
if ($manifest.version -ne $pairedManifest.version) {
    throw 'The qar and qar rust extension versions must match.'
}

$rustVersion = & rustc -vV
if ($LASTEXITCODE -ne 0) { throw 'Could not detect the native Rust target.' }
$hostLine = $rustVersion | Where-Object { $_ -like 'host: *' } | Select-Object -First 1
if (-not $hostLine) { throw 'rustc did not report a host target.' }
$rustTarget = $hostLine.Substring(6)
$platform = switch -Regex ($rustTarget) {
    '^x86_64-pc-windows-' { 'win32-x64'; break }
    '^aarch64-pc-windows-' { 'win32-arm64'; break }
    '^x86_64-unknown-linux-' { 'linux-x64'; break }
    '^aarch64-unknown-linux-' { 'linux-arm64'; break }
    '^x86_64-apple-darwin$' { 'darwin-x64'; break }
    '^aarch64-apple-darwin$' { 'darwin-arm64'; break }
    default { throw "No qar VSIX target for $rustTarget." }
}
$binaryStem = if ($QarRust) { 'qar-rust-discover' } else { 'qar' }
$binaryName = if ($IsWindows) { "$binaryStem.exe" } else { $binaryStem }

if (-not $PackageOnly) {
    $codeCli = Get-Command -Name $CodeCommand -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (-not $codeCli) {
        throw 'Install VS Code Desktop and make its code CLI available, or pass -CodeCommand with its path.'
    }
    $codeVersion = @(& $codeCli.Source --version)
    if ($LASTEXITCODE -ne 0) { throw 'The VS Code CLI could not report its version.' }
    $codeArch = ($codeVersion | Select-Object -Last 1).Trim()
    if ($codeArch -ne ($platform.Split('-')[-1])) {
        throw "VS Code reports $codeArch, but Rust would build $platform."
    }
}

Push-Location -LiteralPath $repository
try {
    if ($QarRust) {
        & cargo build --locked --release -p qar-test --bin qar-rust-discover --target $rustTarget --target-dir target/standalone
    } else {
        & cargo build-local --target $rustTarget
    }
    if ($LASTEXITCODE -ne 0) { throw 'Building the qar executable failed.' }
} finally {
    Pop-Location
}

$binary = Join-Path $repository "target/standalone/$rustTarget/release/$binaryName"
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw "The build did not produce $binary."
}
$output = Join-Path $repository 'target/vscode'
[IO.Directory]::CreateDirectory($output) | Out-Null
$vsix = Join-Path $output "$extensionId-$($manifest.version)-$platform.vsix"
$temporaryVsix = Join-Path $output ([guid]::NewGuid().ToString() + '.tmp')

function Add-PackageText($archive, [string] $name, [string] $text) {
    $entry = $archive.CreateEntry($name)
    $writer = [IO.StreamWriter]::new($entry.Open(), [Text.UTF8Encoding]::new($false))
    try {
        $writer.Write($text)
    } finally {
        $writer.Dispose()
    }
}

$description = [Security.SecurityElement]::Escape($manifest.description)
$displayName = [Security.SecurityElement]::Escape($manifest.displayName)
$iconTag = ''
$iconAsset = ''
if ($manifest.PSObject.Properties['icon']) {
    $iconTag = "<Icon>extension/$($manifest.icon)</Icon>"
    $iconAsset = '<Asset Type="Microsoft.VisualStudio.Services.Icons.Default" Path="extension/{0}" Addressable="true" />' -f $manifest.icon
}
$vsixManifest = @"
<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
  <Metadata>
    <Identity Language="en-US" Id="$($manifest.name)" Version="$($manifest.version)" Publisher="$($manifest.publisher)" TargetPlatform="$platform" />
    <DisplayName>$displayName</DisplayName>
    <Description xml:space="preserve">$description</Description>
    $iconTag
    <Categories>Testing</Categories>
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="$($manifest.engines.vscode)" />
      <Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="ui" />
      <Property Id="Microsoft.VisualStudio.Code.ExecutesCode" Value="true" />
    </Properties>
  </Metadata>
  <Installation><InstallationTarget Id="Microsoft.VisualStudio.Code" /></Installation>
  <Dependencies />
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true" />
    $iconAsset
  </Assets>
</PackageManifest>
"@
$contentTypes = @"
<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="vsixmanifest" ContentType="text/xml" />
  <Default Extension="json" ContentType="application/json" />
  <Default Extension="js" ContentType="application/javascript" />
  <Default Extension="md" ContentType="text/markdown" />
  <Default Extension="png" ContentType="image/png" />
  <Override PartName="/extension/bin/$binaryName" ContentType="application/octet-stream" />
</Types>
"@

try {
    $archive = [IO.Compression.ZipFile]::Open($temporaryVsix, [IO.Compression.ZipArchiveMode]::Create)
    try {
        Add-PackageText $archive 'extension.vsixmanifest' $vsixManifest
        Add-PackageText $archive '[Content_Types].xml' $contentTypes
        $files = @('package.json', 'README.md', 'extension.js')
        if (-not $QarRust) { $files += @('cli.js', 'model.js', 'record.js', 'testing.js', 'refresh.js') }
        foreach ($file in $files) {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, (Join-Path $extension $file), "extension/$file"
            ) | Out-Null
        }
        $icons = Join-Path $extension 'icons'
        foreach ($icon in Get-ChildItem -LiteralPath $icons -File -Filter '*.png') {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, $icon.FullName, "extension/icons/$($icon.Name)"
            ) | Out-Null
        }
        $entry = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $binary, "extension/bin/$binaryName")
        if (-not $IsWindows) {
            # ZIP stores the Unix regular-file mode and executable bits in the high word.
            $entry.ExternalAttributes = 0x81ED0000  # 0100755 shifted left 16 bits
        }
    } finally {
        $archive.Dispose()
    }
    [IO.File]::Move($temporaryVsix, $vsix, $true)
} finally {
    [IO.File]::Delete($temporaryVsix)
}

Write-Host "Packaged $vsix"
if (-not $PackageOnly) {
    $profileArgs = @()
    if ($VsCodeProfile) {
        $profileArgs = @('--profile', $VsCodeProfile)
    }
    & $codeCli.Source --install-extension $vsix --force @profileArgs
    if ($LASTEXITCODE -ne 0) { throw 'VS Code could not install qar.' }

    $installed = @(& $codeCli.Source --list-extensions --show-versions @profileArgs)
    if ($LASTEXITCODE -ne 0 -or "$extensionId@$($manifest.version)" -notin $installed) {
        throw 'VS Code did not report the expected qar extension version.'
    }
    Write-Host "Verified $extensionId@$($manifest.version). Reload VS Code windows to use the updated extension."
}
