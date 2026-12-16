# Показывает, какое приложение открывает каждый формат, поддерживаемый Rilux.
# С ключом -Reset сбрасывает сохранённый выбор пользователя (UserChoice) для форматов,
# закреплённых за другим приложением, и открывает параметры, где Rilux
# назначается по умолчанию кнопкой «Установить по умолчанию».

param([switch]$Reset, [switch]$SkipRaw)

$raw = '.dng','.cr2','.cr3','.crw','.nef','.nrw','.arw','.srf','.sr2','.orf','.rw2','.raf',
       '.pef','.srw','.raw','.rwl','.3fr','.erf','.kdc','.mrw','.x3f'

$exts = (Get-Item -LiteralPath 'Registry::HKEY_CURRENT_USER\Software\Rilux\Capabilities\FileAssociations').Property
$base = 'Registry::HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts'
$other = @()
foreach ($e in $exts) {
    $prog = $null
    foreach ($k in 'UserChoiceLatest', 'UserChoice') {
        $p = (Get-ItemProperty -LiteralPath "$base\$e\$k" -Name ProgId -ErrorAction SilentlyContinue).ProgId
        if ($p) { $prog = $p; break }
    }
    $state = if (-not $prog) { '-' } elseif ($prog -eq 'Rilux.Image') { 'Rilux' } else { $prog }
    if ($prog -and $prog -ne 'Rilux.Image' -and -not ($SkipRaw -and $raw -contains $e)) { $other += $e }
    '{0,-7} {1}' -f $e, $state
}
"Закреплено за другими приложениями: $($other.Count)"

if ($Reset -and $other.Count -gt 0) {
    $failed = @()
    foreach ($e in $other) {
        foreach ($k in 'UserChoiceLatest', 'UserChoice') {
            $path = "$base\$e\$k"
            if (Test-Path -LiteralPath $path) {
                try { Remove-Item -LiteralPath $path -Recurse -Force -ErrorAction Stop }
                catch { $failed += "$e\$k" }
            }
        }
    }
    if ($failed) { 'Не удалось сбросить: ' + ($failed -join ', ') } else { 'Прежний выбор сброшен.' }
    Start-Process 'ms-settings:defaultapps?registeredAppUser=Rilux'
}
