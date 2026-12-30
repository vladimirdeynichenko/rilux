# Установка Rilux для текущего пользователя (без прав администратора).
# Копирует exe в %LOCALAPPDATA%\Programs\Rilux, регистрирует приложение как
# обработчик изображений, создаёт ярлык в меню «Пуск» и открывает параметры
# Windows, где Rilux назначается приложением по умолчанию.

# -Update — обновление из самой программы: дождаться, пока она закроется, заменить файлы
# и открыть её снова (со снимком из RILUX_REOPEN).
param([string]$Source, [switch]$NoSettings, [switch]$Update)

# exe рядом со скриптом (переносимый архив) или результат сборки (папка проекта).
if (-not $Source) {
    $Source = @("$PSScriptRoot\Rilux.exe", "$PSScriptRoot\..\..\target\release\rilux.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}

$ErrorActionPreference = 'Stop'
# Сообщения — на языке Windows: русский или английский.
$Ru = (Get-UICulture).Name -like 'ru*'
function T([string]$ru, [string]$en) { if ($Ru) { $ru } else { $en } }
$AppName = 'Rilux'
$ProgId  = 'Rilux.Image'
$Dir     = Join-Path $env:LOCALAPPDATA 'Programs\Rilux'
$Exe     = Join-Path $Dir 'Rilux.exe'

$Exts = @(
    'jpg','jpeg','jpe','jfif','png','apng','gif','webp','bmp','dib','tif','tiff','ico','cur',
    'tga','hdr','exr','pnm','pbm','pgm','ppm','pam','dds','qoi','ff','svg','svgz',
    'heic','heif','hif','avif','jxl','jxr','wdp','hdp',
    'dng','cr2','cr3','crw','nef','nrw','arw','srf','sr2','orf','rw2','raf','pef','srw','raw','rwl','3fr','erf','kdc','mrw','x3f'
)

$reopen = $env:RILUX_REOPEN
Remove-Item Env:RILUX_REOPEN -ErrorAction SilentlyContinue
trap {
    if (-not $Update) { break }
    # Консоли у обновления нет: об ошибке говорим окном и возвращаем прежнюю версию.
    $text = T "Не получилось обновить Rilux: $_`n`nСкачайте новую версию на странице github.com/vladimirdeynichenko/rilux" "Rilux was not updated: $_`n`nDownload the new version from github.com/vladimirdeynichenko/rilux"
    if (-not $env:CI) { (New-Object -ComObject WScript.Shell).Popup($text, 0, 'Rilux', 16) | Out-Null }
    if (Test-Path $Exe) { Start-Process $Exe }
    exit 1
}

if (-not $Source -or -not (Test-Path $Source)) {
    throw (T 'Не найден Rilux.exe рядом с установщиком (или выполните cargo build --release)' 'Rilux.exe is missing next to the installer (or run cargo build --release)')
}

# Программа раньше называлась Viewer: переносим настройки и убираем старую регистрацию.
$oldSettings = Join-Path $env:APPDATA 'Viewer'
$newSettings = Join-Path $env:APPDATA 'Rilux'
if ((Test-Path (Join-Path $oldSettings 'settings.ron')) -and -not (Test-Path $newSettings)) {
    Copy-Item $oldSettings $newSettings -Recurse
}
$oldUninstall = Join-Path $env:LOCALAPPDATA 'Programs\Viewer\uninstall.ps1'
if (Test-Path $oldUninstall) {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $oldUninstall | Out-Null
}

$running = @(Get-Process -Name 'Rilux' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe })
if ($Update) {
    # Окна закрываются сами: успеют сохранить настройки и дописать файлы.
    $running | ForEach-Object { $_.CloseMainWindow() | Out-Null }
    $running | ForEach-Object { $_.WaitForExit(15000) | Out-Null }
}
$running | Where-Object { -not $_.HasExited } | ForEach-Object { $_.Kill(); $_.WaitForExit(5000) | Out-Null }
New-Item -ItemType Directory -Force $Dir | Out-Null
# Сначала копия рядом: если места не хватит, прежняя программа останется целой.
Copy-Item $Source "$Exe.new" -Force
Move-Item "$Exe.new" $Exe -Force
Copy-Item "$PSScriptRoot\uninstall.ps1" (Join-Path $Dir 'uninstall.ps1') -Force
# Снимаем пометку «загружено из интернета», если архив скачали.
Get-ChildItem $Dir -File | Unblock-File

function Set-Reg([string]$Key, [string]$Name, $Value) {
    $path = "Registry::HKEY_CURRENT_USER\$Key"
    if (-not (Test-Path -LiteralPath $path)) { New-Item -Path $path -Force | Out-Null }
    if ($Name -eq '') { Set-Item -LiteralPath $path -Value $Value }
    else { New-ItemProperty -LiteralPath $path -Name $Name -Value $Value -PropertyType String -Force | Out-Null }
}

$open = "`"$Exe`" `"%1`""

# ProgID — как Windows открывает файлы через Rilux.
Set-Reg "Software\Classes\$ProgId" '' (T 'Изображение' 'Image')
Set-Reg "Software\Classes\$ProgId" 'FriendlyTypeName' (T 'Изображение' 'Image')
Set-Reg "Software\Classes\$ProgId\DefaultIcon" '' "`"$Exe`",0"
Set-Reg "Software\Classes\$ProgId\shell" '' 'open'
Set-Reg "Software\Classes\$ProgId\shell\open" 'FriendlyAppName' $AppName
Set-Reg "Software\Classes\$ProgId\shell\open\command" '' $open

# Пункт «Открыть с помощью».
Set-Reg "Software\Classes\Applications\Rilux.exe" 'FriendlyAppName' $AppName
Set-Reg "Software\Classes\Applications\Rilux.exe\DefaultIcon" '' "`"$Exe`",0"
Set-Reg "Software\Classes\Applications\Rilux.exe\shell\open\command" '' $open

# Возможности приложения — по ним Windows показывает его в «Приложениях по умолчанию».
$caps = "Software\$AppName\Capabilities"
Set-Reg $caps 'ApplicationName' $AppName
Set-Reg $caps 'ApplicationDescription' (T 'Лёгкий просмотрщик изображений' 'Lightweight image viewer')
Set-Reg $caps 'ApplicationIcon' "`"$Exe`",0"
foreach ($e in $Exts) {
    Set-Reg "$caps\FileAssociations" ".$e" $ProgId
    Set-Reg "Software\Classes\.$e\OpenWithProgids" $ProgId ''
    Set-Reg "Software\Classes\Applications\Rilux.exe\SupportedTypes" ".$e" ''
    # Обработчик расширения: действует, пока пользователь не выбрал другое
    # приложение явно (выбор пользователя в UserChoice всегда приоритетнее).
    $extKey = "Registry::HKEY_CURRENT_USER\Software\Classes\.$e"
    $prev = (Get-ItemProperty -LiteralPath $extKey -ErrorAction SilentlyContinue).'(default)'
    if ($prev -and $prev -ne $ProgId) { Set-Reg "Software\Classes\.$e" 'Rilux.Backup' $prev }
    Set-Reg "Software\Classes\.$e" '' $ProgId
}
Set-Reg 'Software\RegisteredApplications' $AppName $caps

# Запись в «Установленных приложениях».
$un = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Rilux'
Set-Reg $un 'DisplayName' $AppName
Set-Reg $un 'DisplayIcon' "`"$Exe`",0"
Set-Reg $un 'Publisher' $AppName
Set-Reg $un 'DisplayVersion' (Get-Item $Exe).VersionInfo.ProductVersion
Set-Reg $un 'InstallLocation' $Dir
Set-Reg $un 'UninstallString' "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$Dir\uninstall.ps1`""
New-ItemProperty -LiteralPath "Registry::HKEY_CURRENT_USER\$un" -Name 'NoModify' -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -LiteralPath "Registry::HKEY_CURRENT_USER\$un" -Name 'NoRepair' -Value 1 -PropertyType DWord -Force | Out-Null

# Ярлык в меню «Пуск».
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Rilux.lnk'
$sh = New-Object -ComObject WScript.Shell
$s = $sh.CreateShortcut($lnk); $s.TargetPath = $Exe; $s.WorkingDirectory = $Dir
$s.IconLocation = "$Exe,0"; $s.Description = T 'Просмотр изображений' 'Image viewer'; $s.Save()

# Сообщить проводнику об изменении ассоциаций.
Add-Type -Namespace Win32 -Name Shell -MemberDefinition @'
[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, System.IntPtr a, System.IntPtr b);
'@
[Win32.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)

Write-Host (T "Установлено: $Exe" "Installed: $Exe")
# Windows не позволяет программам самим назначать себя по умолчанию —
# открываем страницу параметров Rilux, где это делается одной кнопкой.
if ($Update) {
    if ($reopen) { Start-Process $Exe -ArgumentList "`"$reopen`"" } else { Start-Process $Exe }
} elseif (-not $NoSettings) { Start-Process "ms-settings:defaultapps?registeredAppUser=$AppName" }
