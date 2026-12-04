param(
    [string]$InputDirectory = 'C:\MinPlayerInput',
    [string]$ResultDirectory = 'C:\MinPlayerResult',
    [switch]$HostCheck,
    [switch]$CandidateOnly,
    [ValidatePattern('^\d+\.\d+\.\d+(?:-[A-Za-z0-9.-]+)?$')]
    [string]$PreviousVersion = '1.0.0-beta.2',
    [ValidatePattern('^\d+\.\d+\.\d+(?:-[A-Za-z0-9.-]+)?$')]
    [string]$CandidateVersion = '1.0.0-beta.3'
)

$ErrorActionPreference = 'Stop'
$log = Join-Path $ResultDirectory 'installer-checks.txt'
$appDirectory = if ($HostCheck) { Join-Path $ResultDirectory 'Installed' } else { Join-Path $env:LOCALAPPDATA 'Programs\MinPlayer' }
$dataDirectory = if ($HostCheck) { Join-Path $ResultDirectory 'Library' } else { Join-Path $env:LOCALAPPDATA 'MinPlayer' }
$database = Join-Path $dataDirectory 'library.db'
$application = Join-Path $appDirectory 'MinPlayer.exe'
$uninstallEntry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{C2B7AB82-B753-4D14-A8AA-278FCA44AAF5}_is1'

function Assert([bool]$Passed, [string]$Message) {
    if (!$Passed) { throw $Message }
    "PASS $Message" | Add-Content -LiteralPath $log -Encoding UTF8
}

function Install([string]$Version) {
    $installer = Join-Path $InputDirectory "MinPlayer-$Version-win-x64.exe"
    $setupLog = Join-Path $ResultDirectory "$Version-install.log"
    $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/TASKS=', '/NOCLOSEAPPLICATIONS', "/LOG=`"$setupLog`"")
    if ($HostCheck) { $arguments += @('/NOICONS', "/DIR=`"$appDirectory`"") }
    $setup = Start-Process -FilePath $installer -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru
    Assert ($setup.ExitCode -eq 0) "Cài $Version thành công (exit $($setup.ExitCode))."
    Assert ((Get-ItemProperty -LiteralPath $uninstallEntry).DisplayVersion -eq $Version) "HKCU đăng ký MinPlayer $Version."
    Assert (Test-Path -LiteralPath $application -PathType Leaf) "Bản cài nằm đúng thư mục đã chọn."
}

function Read-Number([string]$Sql) {
    if (!(Test-Path -LiteralPath $database)) { return 0L }
    return [InstalledSqlite]::Read($database, $Sql)
}

function Wait-Number([string]$Sql, [long]$Minimum) {
    $until = [DateTime]::UtcNow.AddSeconds(25)
    do {
        try {
            $value = Read-Number $Sql
            if ($value -ge $Minimum) { return $value }
        } catch {}
        Start-Sleep -Milliseconds 300
    } while ([DateTime]::UtcNow -lt $until)
    return 0L
}

function Check-Playback([string]$Media, [string]$Sql, [long]$Minimum, [string]$Description) {
    $file = Join-Path $InputDirectory $Media
    $player = Start-Process -FilePath $application -ArgumentList @("`"$file`"") -WorkingDirectory $appDirectory -PassThru
    try {
        $observed = Wait-Number $Sql $Minimum
        Assert ($observed -ge $Minimum) "$Description ($observed)."
        $modules = (Get-Process -Id $player.Id -ErrorAction Stop).Modules
        Assert (($modules | Where-Object { $_.ModuleName -eq 'coreclr.dll' }).FileName -eq (Join-Path $appDirectory 'coreclr.dll')) 'Ứng dụng dùng coreclr của bộ cài.'
        Assert (($modules | Where-Object { $_.ModuleName -eq 'libvlc.dll' }).FileName -eq (Join-Path $appDirectory 'libvlc\win-x64\libvlc.dll')) 'Ứng dụng dùng libvlc x64 của bộ cài.'
        return $observed
    }
    finally {
        # Chỉ dừng tiến trình MinPlayer vừa tạo trong Sandbox thử nghiệm.
        if (!$player.HasExited) {
            $null = $player.CloseMainWindow()
            if (!$player.WaitForExit(5000)) { Stop-Process -Id $player.Id -Force }
        }
    }
}

try {
    "Windows build $([System.Environment]::OSVersion.Version), $([DateTime]::Now.ToString('s'))" | Set-Content -LiteralPath $log -Encoding UTF8
    Assert (!(Test-Path -LiteralPath $uninstallEntry)) 'Chưa có bản cài MinPlayer trong tài khoản thử nghiệm.'
    Assert (!(Test-Path -LiteralPath $appDirectory) -and !(Test-Path -LiteralPath $dataDirectory)) 'Thư mục chương trình và dữ liệu còn trống.'
    if ($HostCheck) {
        $env:MINPLAYER_DATA_DIRECTORY = $dataDirectory
        'HOST: phát tệp cục bộ trên máy phát triển với chương trình và dữ liệu riêng trong workspace.' | Add-Content -LiteralPath $log -Encoding UTF8
    } else {
        # Đọc bảng định tuyến đang hoạt động trước khi cài để xác minh môi trường offline.
        $networkRoutes = @(Get-NetRoute -PolicyStore ActiveStore |
            Where-Object DestinationPrefix -In @('0.0.0.0/0', '::/0'))
        Assert ($networkRoutes.Count -eq 0) 'Windows thử nghiệm không có tuyến mặc định IPv4 hoặc IPv6.'
        $dotnetOnPath = [bool](Get-Command dotnet -ErrorAction SilentlyContinue)
        "THÔNG TIN dotnet trên PATH: $dotnetOnPath. Ca phát sẽ xác minh đường dẫn coreclr thực tế." |
            Add-Content -LiteralPath $log -Encoding UTF8
    }
    $initialVersion = if ($CandidateOnly) { $CandidateVersion } else { $PreviousVersion }
    Install $initialVersion

    # Đọc SQLite do chính MinPlayer tạo để xác minh phát offline qua trạng thái đã lưu.
    $sqliteCopy = Join-Path $env:TEMP "minplayer-sqlite-$([guid]::NewGuid()).dll"
    Copy-Item -LiteralPath (Join-Path $appDirectory 'e_sqlite3.dll') -Destination $sqliteCopy
    $sqlite = $sqliteCopy.Replace('"', '""')
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class InstalledSqlite
{
    [DllImport(@"$sqlite", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_open_v2(byte[] path, out IntPtr db, int flags, IntPtr vfs);
    [DllImport(@"$sqlite", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_close(IntPtr db);
    [DllImport(@"$sqlite", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_prepare_v2(IntPtr db, byte[] sql, int length, out IntPtr statement, IntPtr tail);
    [DllImport(@"$sqlite", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_step(IntPtr statement);
    [DllImport(@"$sqlite", CallingConvention=CallingConvention.Cdecl)]
    static extern long sqlite3_column_int64(IntPtr statement, int column);
    [DllImport(@"$sqlite", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_finalize(IntPtr statement);
    public static long Read(string path, string sql)
    {
        IntPtr db, statement;
        int opened = sqlite3_open_v2(Encoding.UTF8.GetBytes(path + "\0"), out db, 1, IntPtr.Zero);
        try
        {
            if (opened != 0) throw new InvalidOperationException("SQLite open " + opened);
            if (sqlite3_prepare_v2(db, Encoding.UTF8.GetBytes(sql + "\0"), -1, out statement, IntPtr.Zero) != 0)
                throw new InvalidOperationException("SQLite prepare");
            try { return sqlite3_step(statement) == 100 ? sqlite3_column_int64(statement, 0) : 0L; }
            finally { sqlite3_finalize(statement); }
        }
        finally { if (db != IntPtr.Zero) sqlite3_close(db); }
    }
}
"@
    $historySql = 'SELECT count(*) FROM music_history;'
    $progressSql = 'SELECT coalesce(max(elapsed_ms),0) FROM video_progress;'
    $null = Check-Playback 'Offline.mp3' $historySql 1 'MP3 phát offline và lưu lịch sử'
    $null = Check-Playback 'Offline.mp4' $progressSql 4000 'MP4 phát offline và lưu vị trí'
    if (!$CandidateOnly) {
        $position = Read-Number $progressSql
        $mediaCount = Read-Number 'SELECT count(*) FROM media;'
        $hash = (Get-FileHash -LiteralPath $database -Algorithm SHA256).Hash

        Install $CandidateVersion
        Assert ((Get-FileHash -LiteralPath $database -Algorithm SHA256).Hash -eq $hash) 'Nâng cấp giữ nguyên tệp chỉ mục.'
        Assert ((Read-Number 'SELECT count(*) FROM media;') -eq $mediaCount) "Nâng cấp giữ đủ $mediaCount mục thư viện."
        $null = Check-Playback 'Offline.mp4' $progressSql ($position + 2500) 'Bản mới mở phim từ vị trí đã lưu'
    }

    $uninstaller = Get-ChildItem -LiteralPath $appDirectory -Filter 'unins*.exe' -File | Select-Object -First 1
    if (!$uninstaller) { throw 'Thiếu trình gỡ cài đặt.' }
    $uninstallLog = Join-Path $ResultDirectory 'uninstall.log'
    $remove = Start-Process -FilePath $uninstaller.FullName -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES',
        '/NORESTART',"/LOG=`"$uninstallLog`"") -WindowStyle Hidden -Wait -PassThru
    Assert ($remove.ExitCode -eq 0) "Gỡ cài đặt thành công (exit $($remove.ExitCode))."
    Assert (!(Test-Path -LiteralPath $application)) 'Gỡ cài đặt đã bỏ chương trình.'
    Assert (!(Test-Path -LiteralPath $uninstallEntry)) 'Gỡ cài đặt đã bỏ mục trong HKCU.'
    Assert (Test-Path -LiteralPath $database -PathType Leaf) 'Gỡ cài đặt giữ dữ liệu thư viện.'
    'COMPLETE' | Add-Content -LiteralPath $log -Encoding UTF8
}
catch {
    "FAIL $($_.ToString())" | Add-Content -LiteralPath $log -Encoding UTF8
    throw
}
