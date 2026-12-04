#Requires -Version 7.0
param(
    [ValidateRange(1, 65535)]
    [int]$Build = 3,
    [string]$Compiler = 'C:\Program Files\Inno Setup 7\ISCC.exe',
    [ValidateSet('Trial', 'Candidate', 'Release')]
    [string]$Mode = 'Trial',
    [ValidatePattern('^[a-fA-F0-9]{40}$')]
    [string]$SigningThumbprint,
    [switch]$MachineCertificateStore,
    [string]$SignTool,
    [uri]$TimestampUrl = 'http://timestamp.digicert.com'
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'ReleaseAuthenticode.ps1')
$repo = Split-Path -Parent $PSScriptRoot
$version = if ($Mode -eq 'Trial') { "1.0.0-beta.$Build" } else { '1.0.0' }
$fileVersion = if ($Mode -eq 'Trial') { "1.0.0.$Build" } else { '1.0.0.0' }
$outputDirectory = switch ($Mode) {
    'Trial' { 'artifacts\installer' }
    'Candidate' { 'artifacts\phase6\unsigned' }
    'Release' { 'artifacts\release' }
}

if ($Mode -eq 'Release') {
    if (!$SigningThumbprint) { throw 'Cần chỉ định dấu vân tay chứng chỉ ký mã của chủ thể phát hành.' }
    $store = if ($MachineCertificateStore) { 'Cert:\LocalMachine\My' } else { 'Cert:\CurrentUser\My' }
    $certificate = Get-ChildItem -Path $store -CodeSigningCert |
        Where-Object { $_.Thumbprint -eq $SigningThumbprint -and $_.HasPrivateKey -and $_.NotBefore -le (Get-Date) -and $_.NotAfter -gt (Get-Date) }
    if (!$certificate) { throw "Không tìm thấy chứng chỉ ký mã phù hợp trong $store." }
    $SignTool = Resolve-ReleaseSignTool $SignTool
}

$output = (New-Item -ItemType Directory -Force (Join-Path $repo $outputDirectory)).FullName
$work = (New-Item -ItemType Directory -Force (Join-Path $repo ".local\packaging\$([guid]::NewGuid())")).FullName
$publish = Join-Path $work 'publish'
$inputs = (New-Item -ItemType Directory -Force (Join-Path $repo '.local\packaging\inputs')).FullName

function Get-CachedInput([string]$Name, [string]$Source) {
    $file = Join-Path $inputs $Name
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) {
        $download = Join-Path $work $Name
        Invoke-WebRequest -Uri $Source -OutFile $download -TimeoutSec 30
        Move-Item -LiteralPath $download -Destination $file -Force
    }
    return $file
}

function Sign-ReleaseFile([string]$Path) {
    & $SignTool sign @signArguments $Path
    if ($LASTEXITCODE -ne 0) { throw "Ký Authenticode thất bại: $Path" }
    Assert-ReleaseSignature $Path $SignTool $SigningThumbprint
}

if (!(Test-Path -LiteralPath $Compiler -PathType Leaf)) {
    $Compiler = (Get-Command ISCC.exe -ErrorAction Stop).Source
}

$language = Get-CachedInput 'Vietnamese.isl' 'https://raw.githubusercontent.com/jrsoftware/issrc/refs/heads/main/Files/Languages/Unofficial/Vietnamese.isl'
$lgpl = Get-CachedInput 'LGPL-2.1.txt' 'https://raw.githubusercontent.com/videolan/vlc-3.0/master/COPYING.LIB'
$apache = Join-Path $repo 'src\MinPlayer.App\Assets\MaterialSymbols-LICENSE.txt'
$innoLicense = (Get-Item -LiteralPath (Join-Path (Split-Path -Parent $Compiler) 'license.txt')).FullName

# Dùng biểu tượng từ bản Stitch cho tệp cài đặt và lối tắt.
$icon = Join-Path $PSScriptRoot 'MinPlayer.ico'
$project = Join-Path $repo 'src\MinPlayer.App\MinPlayer.App.csproj'
dotnet publish $project -c Release -r win-x64 --self-contained true -m:1 --disable-build-servers -o $publish `
    "-p:Version=$version" "-p:FileVersion=$fileVersion" "-p:ApplicationIcon=$icon" `
    '-p:VlcWindowsX64Enabled=true' '-p:VlcWindowsX86Enabled=false' '-p:VlcWindowsArm64Enabled=false'
if ($LASTEXITCODE -ne 0) { throw "Xuất bản .NET thất bại ($LASTEXITCODE)." }

foreach ($binary in @('MinPlayer.exe', 'coreclr.dll', 'PresentationFramework.dll', 'e_sqlite3.dll', 'libvlc\win-x64\libvlc.dll')) {
    if (!(Test-Path -LiteralPath (Join-Path $publish $binary) -PathType Leaf)) { throw "Thiếu tệp khi xuất bản: $binary" }
}

$licenses = (New-Item -ItemType Directory -Force (Join-Path $publish 'Licenses')).FullName
Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination (Join-Path $licenses 'MinPlayer-MIT.txt')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'THIRD-PARTY-NOTICES.md'),$lgpl -Destination $licenses
Copy-Item -LiteralPath $apache -Destination (Join-Path $licenses 'Apache-2.0.txt')
Copy-Item -LiteralPath $innoLicense -Destination (Join-Path $licenses 'Inno-Setup.txt')
$nuget = (dotnet nuget locals global-packages --list) -replace '^global-packages:\s*', ''
$included = (Get-Content -Raw (Join-Path $publish 'MinPlayer.runtimeconfig.json') | ConvertFrom-Json).runtimeOptions.includedFrameworks
foreach ($runtime in $included) {
    $foundation = Join-Path $nuget "$($runtime.name.ToLowerInvariant()).runtime.win-x64\$($runtime.version)"
    $license = Get-ChildItem -LiteralPath $foundation -File | Where-Object Name -In @('LICENSE', 'LICENSE.TXT')
    if (!$license) { throw "Thiếu giấy phép runtime $($runtime.name)." }
    Copy-Item -LiteralPath $license.FullName -Destination (Join-Path $licenses "$($runtime.name)-License.txt")
    $notice = Join-Path $foundation 'THIRD-PARTY-NOTICES.TXT'
    if (Test-Path -LiteralPath $notice) {
        Copy-Item -LiteralPath $notice -Destination (Join-Path $licenses "$($runtime.name)-ThirdPartyNotices.txt")
    }
}

$compilerArguments = @("/DBuildVersion=$version", "/DFileVersion=$fileVersion", "/DPublishPath=$publish",
    "/DOutputPath=$work", "/DAppIcon=$icon", "/DLanguageFile=$language")
if ($Mode -eq 'Release') {
    $signArguments = @('/sha1', $SigningThumbprint, '/fd', 'SHA256', '/tr', $TimestampUrl.AbsoluteUri, '/td', 'SHA256')
    if ($MachineCertificateStore) { $signArguments += '/sm' }
    Sign-ReleaseFile (Join-Path $publish 'MinPlayer.exe')
    Sign-ReleaseFile (Join-Path $publish 'MinPlayer.dll')

    # Inno Setup ký cả các bản sao tạm và trình gỡ cài trong lúc đóng gói.
    $innoArguments = $signArguments | ForEach-Object { '$q' + $_.Replace('$', '$$') + '$q' }
    $innoSigner = '$q' + $SignTool.Replace('$', '$$') + '$q sign ' + ($innoArguments -join ' ') + ' $f'
    $compilerArguments += @('/DMinPlayerReleaseSigning', '--no-ide-signtools', "--signtool=MinPlayerRelease=$innoSigner")
}
& $Compiler @compilerArguments (Join-Path $PSScriptRoot 'MinPlayer.iss')
if ($LASTEXITCODE -ne 0) { throw "Tạo bộ cài Inno Setup thất bại ($LASTEXITCODE)." }

$fileName = "MinPlayer-$version-win-x64.exe"
$installer = Join-Path $work $fileName
if ($Mode -eq 'Release') { Assert-ReleaseSignature $installer $SignTool $SigningThumbprint }
Move-Item -LiteralPath $installer -Destination $output -Force
$result = Get-Item -LiteralPath (Join-Path $output $fileName)
if ($Mode -eq 'Release') {
    $sha256 = (Get-FileHash -LiteralPath $result.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$sha256  $fileName" | Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Encoding ascii
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'THIRD-PARTY-NOTICES.md') -Destination $output -Force
}
$result | Select-Object FullName, Length
