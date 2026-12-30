# Собирает переносимый установщик: dist\Rilux-<версия>.zip
# Внутри: Rilux.exe, install.cmd / uninstall.cmd (запуск двойным щелчком) и скрипты.

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot "..\..")
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"').Matches[0].Groups[1].Value
cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'Сборка не удалась' }

$name  = "Rilux-$version"
$stage = Join-Path 'dist' $name
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null

Copy-Item target\release\rilux.exe (Join-Path $stage 'Rilux.exe')
Copy-Item (Join-Path $PSScriptRoot "install.ps1"), (Join-Path $PSScriptRoot "uninstall.ps1") $stage

$cmd = "@echo off`r`npowershell.exe -NoProfile -ExecutionPolicy Bypass -File `"%~dp0{0}`"`r`npause`r`n"
[IO.File]::WriteAllText((Join-Path $stage 'install.cmd'), ($cmd -f 'install.ps1'), [Text.Encoding]::ASCII)
[IO.File]::WriteAllText((Join-Path $stage 'uninstall.cmd'), ($cmd -f 'uninstall.ps1'), [Text.Encoding]::ASCII)

$readme = @"
Rilux $version — просмотрщик изображений для Windows 10/11

Установка: распакуйте архив и запустите install.cmd (права администратора не нужны).
После установки откроются «Параметры -> Приложения по умолчанию -> Rilux» —
нажмите «Установить по умолчанию».

Удаление: «Параметры -> Приложения -> Установленные приложения -> Rilux»
или uninstall.cmd из этой папки.

Если Windows покажет «Система Windows защитила ваш компьютер» —
нажмите «Подробнее» -> «Выполнить в любом случае» (программа не подписана).

--------------------------------------------------------------------------------

Rilux $version — image viewer for Windows 10/11

To install, extract the archive and run install.cmd (no administrator rights needed).
"Settings -> Default apps -> Rilux" will open: click "Set default".

To uninstall, open "Settings -> Apps -> Installed apps -> Rilux"
or run uninstall.cmd from this folder.

If Windows shows "Windows protected your PC",
click "More info" -> "Run anyway" (the app is not signed).
"@
[IO.File]::WriteAllText((Join-Path $stage 'README.txt'), $readme, (New-Object Text.UTF8Encoding $true))

$zip = Join-Path 'dist' "$name-windows.zip"
Remove-Item $zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path "$stage\*" -DestinationPath $zip
Get-Item $zip | Select-Object FullName, @{n='MB'; e={[math]::Round($_.Length / 1MB, 1)}}
