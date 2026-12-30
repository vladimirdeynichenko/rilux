# Удаление Rilux, установленного install.ps1.

$ErrorActionPreference = 'SilentlyContinue'
$Dir = Join-Path $env:LOCALAPPDATA 'Programs\Rilux'
$Exe = Join-Path $Dir 'Rilux.exe'

Get-Process -Name 'Rilux' | Where-Object { $_.Path -eq $Exe } | Stop-Process -Force

$caps = 'Registry::HKEY_CURRENT_USER\Software\Rilux\Capabilities\FileAssociations'
$exts = (Get-Item -LiteralPath $caps).Property
foreach ($e in $exts) {
    $key = "Registry::HKEY_CURRENT_USER\Software\Classes\$e"
    Remove-ItemProperty -LiteralPath "$key\OpenWithProgids" -Name 'Rilux.Image'
    $props = Get-ItemProperty -LiteralPath $key
    if ($props.'(default)' -eq 'Rilux.Image') {
        if ($props.'Rilux.Backup') { Set-Item -LiteralPath $key -Value $props.'Rilux.Backup' }
        else { Remove-ItemProperty -LiteralPath $key -Name '(default)' }
    }
    Remove-ItemProperty -LiteralPath $key -Name 'Rilux.Backup'
}
foreach ($k in @(
    'Software\Classes\Rilux.Image',
    'Software\Classes\Applications\Rilux.exe',
    'Software\Rilux',
    'Software\Microsoft\Windows\CurrentVersion\Uninstall\Rilux'
)) { Remove-Item -LiteralPath "Registry::HKEY_CURRENT_USER\$k" -Recurse -Force }
Remove-ItemProperty -LiteralPath 'Registry::HKEY_CURRENT_USER\Software\RegisteredApplications' -Name 'Rilux'

Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Rilux.lnk') -Force
Remove-Item (Join-Path $env:APPDATA 'Rilux') -Recurse -Force
# Сам скрипт лежит в папке установки — удаляем её с задержкой.
Start-Process cmd.exe -ArgumentList "/c timeout /t 2 >nul & rmdir /s /q `"$Dir`"" -WindowStyle Hidden
Write-Host $(if ((Get-UICulture).Name -like 'ru*') { 'Rilux удалён.' } else { 'Rilux has been uninstalled.' })
