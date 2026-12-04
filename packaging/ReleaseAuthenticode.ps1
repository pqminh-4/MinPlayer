function Resolve-ReleaseSignTool([string]$Path) {
    if ($Path) { return (Get-Command $Path -CommandType Application -ErrorAction Stop).Source }

    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $sdkTool = Get-ChildItem -Path "$kits\*\x64\signtool.exe" -File -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1
    if ($sdkTool) { return $sdkTool.FullName }
    return (Get-Command signtool.exe -CommandType Application -ErrorAction Stop).Source
}

function Assert-ReleaseSignature([string]$Path, [string]$Tool, [string]$Thumbprint) {
    # Kiểm tra chuỗi tin cậy, dấu thời gian và đúng chứng chỉ của chủ thể phát hành.
    & $Tool verify /pa /tw /v $Path
    if ($LASTEXITCODE -ne 0) { throw "SignTool không xác minh được chữ ký có dấu thời gian: $Path" }

    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne 'Valid' -or !$signature.TimeStamperCertificate -or
        $signature.SignerCertificate.Thumbprint -ne $Thumbprint) {
        throw "Chữ ký hoặc dấu thời gian không khớp với chứng chỉ phát hành: $Path"
    }
}
