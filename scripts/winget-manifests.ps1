<#
.SYNOPSIS
  Fills the winget manifest templates in manifests\ for a published release.
  Used by .github\workflows\winget.yml; see docs\design\winget.md.

.PARAMETER Tag
  The release tag, e.g. release/0.6.0. The release must be published: the
  installer is downloaded from it to compute its hash.

.PARAMETER OutDir
  Where the three manifests are written. Must be empty or not exist yet, as
  wingetcreate submits every file it finds there.
#>
param(
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][string]$OutDir
)

$ErrorActionPreference = 'Stop'
# The progress bar slows Invoke-WebRequest down a lot in Windows PowerShell.
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $PSScriptRoot
$repository = 'ypo-lite/ypo-lite'

if ($Tag -notmatch '^release/(\d+\.\d+\.\d+)$') { throw "not a release tag: $Tag" }
$version = $Matches[1]

if ((Test-Path $OutDir) -and (Get-ChildItem $OutDir -Force)) { throw "$OutDir is not empty" }
$OutDir = (New-Item -ItemType Directory -Force $OutDir).FullName

# The token only raises the API rate limit; the repository is public.
$headers = @{}
if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
$release = Invoke-RestMethod "https://api.github.com/repos/$repository/releases/tags/$Tag" -Headers $headers
$date = ([datetime]$release.published_at).ToUniversalTime().ToString('yyyy-MM-dd', [cultureinfo]::InvariantCulture)

$installer = Join-Path ([IO.Path]::GetTempPath()) "ypo-lite-setup-$version.exe"
Invoke-WebRequest "https://github.com/$repository/releases/download/$Tag/ypo-lite-setup-$version.exe" -OutFile $installer -UseBasicParsing
$sha256 = (Get-FileHash $installer -Algorithm SHA256).Hash
Remove-Item $installer

# The runtime that this release's installer asks for, not the one in the working
# tree: a silent install does not download it, so winget has to.
$iss = Invoke-RestMethod "https://raw.githubusercontent.com/$repository/refs/tags/$Tag/installer/ypo-lite.iss"
if ($iss -notmatch '(?m)^#define RuntimeMinimum "(\d+\.\d+\.\d+)\.\d+"') {
    throw "RuntimeMinimum not found in installer/ypo-lite.iss at $Tag"
}
$runtime = $Matches[1]

$utf8 = New-Object Text.UTF8Encoding $false
foreach ($template in Get-ChildItem (Join-Path $root 'manifests') -Filter 'Ypo-Lite.Ypo-Lite*.yaml' -File) {
    $text = [IO.File]::ReadAllText($template.FullName, $utf8).
        Replace('@VERSION@', $version).
        Replace('@SHA256@', $sha256).
        Replace('@DATE@', $date).
        Replace('@RUNTIME@', $runtime)
    if ($text -cmatch '@[A-Z0-9_]+@') { throw "$($template.Name): unknown token $($Matches[0])" }
    [IO.File]::WriteAllText((Join-Path $OutDir $template.Name), $text, $utf8)
}

Write-Host "== winget manifests for $version in $OutDir"
