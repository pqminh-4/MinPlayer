#Requires -Version 7.0
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[a-fA-F0-9]{40}$')]
    [string]$SigningThumbprint,
    [string]$SignTool,
    [string]$Directory
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'ReleaseAuthenticode.ps1')
$tag = 'v1.0.0'
$fileName = 'MinPlayer-1.0.0-win-x64.exe'
$checksumName = 'SHA256SUMS.txt'
if (!$Directory) {
    # Mỗi lượt tải vào thư mục riêng để kiểm tra đúng hai tệp của GitHub Release.
    $repo = Split-Path -Parent $PSScriptRoot
    $Directory = (New-Item -ItemType Directory -Path (Join-Path $repo ".local\release-download\$([guid]::NewGuid())") -Force).FullName
    gh release download $tag --repo pqminh-4/MinPlayer --dir $Directory --pattern $fileName --pattern $checksumName
    if ($LASTEXITCODE -ne 0) { throw "Chưa tải được bộ cài và SHA-256 của $tag từ GitHub Releases." }
}

$installer = Get-Item -LiteralPath (Join-Path $Directory $fileName)
$manifest = Get-Content -LiteralPath (Join-Path $Directory $checksumName) -Raw
$pattern = '(?m)^([a-fA-F0-9]{64})  ' + [regex]::Escape($fileName) + '\r?$'
$checksums = [regex]::Matches($manifest, $pattern)
if ($checksums.Count -ne 1) { throw 'Danh sách SHA-256 phải có đúng một dòng cho bộ cài MinPlayer.' }

$expected = $checksums[0].Groups[1].Value
$actual = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash
if ($actual -ne $expected) { throw 'SHA-256 của bộ cài MinPlayer không khớp.' }
# Inno Setup chèn khoảng trắng cuối chuỗi trong tài nguyên phiên bản.
$product = ([string]$installer.VersionInfo.ProductName).TrimEnd()
$version = ([string]$installer.VersionInfo.ProductVersion).TrimEnd()
if ($product -cne 'MinPlayer' -or $version -ne '1.0.0') {
    throw "Thông tin bộ cài không khớp với MinPlayer $tag."
}

$tool = Resolve-ReleaseSignTool $SignTool
Assert-ReleaseSignature $installer.FullName $tool $SigningThumbprint
$installer | Select-Object FullName, Length, @{Name = 'SHA256'; Expression = { $actual }}
