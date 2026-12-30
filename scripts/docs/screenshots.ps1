# Снимает скриншоты для README (docs/screenshots/*.webp) и рисует баннеры docs/banner-*.png.
# Нужны собранный target/release/rilux.exe (cargo build --release) и Python с numpy и Pillow.
# Программа запускается с отдельной папкой настроек и сама сохраняет кадр
# своего окна (режим RILUX_CAPTURE), поэтому ваши настройки и экран не затрагиваются.

# -Only main,info — переснять только указанные сцены.
# -Lang en — кадры с английским интерфейсом, в docs/screenshots/en.
param([string[]]$Only, [ValidateSet('ru', 'en')][string]$Lang = 'ru')

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '../..')
$exe = Join-Path $root 'target/release/rilux.exe'
$docs = Join-Path $root 'docs/screenshots'
if ($Lang -eq 'en') { $docs = Join-Path $docs 'en' }
$work = Join-Path ([IO.Path]::GetTempPath()) 'rilux-docs'
$out = Join-Path $work "raw-$Lang"
$demo = Join-Path $work 'demo'
New-Item -ItemType Directory -Force $out, $demo | Out-Null

if (-not (Get-ChildItem $demo -File -ErrorAction SilentlyContinue)) {
    python (Join-Path $PSScriptRoot 'demo_images.py') $demo
    if ($LASTEXITCODE -ne 0) { throw 'Не удалось создать демо-изображения' }
}

# Для английских кадров — те же снимки с английскими именами.
$names = @{ 'Абстракция.jpg' = 'Abstract.jpg'; 'Горный закат.jpg' = 'Alpine sunset.jpg'; 'Дюны.jpg' = 'Dunes.jpg'
    'Пиксель-арт.png' = 'Pixel art.png'; 'Прозрачность.png' = 'Transparency.png'; 'Северное сияние.jpg' = 'Northern lights.jpg'; 'Фрактал.png' = 'Fractal.png' }
if ($Lang -eq 'en') {
    $ru = $demo
    $demo = Join-Path $work 'demo-en'
    New-Item -ItemType Directory -Force $demo | Out-Null
    foreach ($n in $names.Keys) { Copy-Item (Join-Path $ru $n) (Join-Path $demo $names[$n]) -Force }
}

function Invoke-Scene([string]$Name, [string]$File, [string]$Steps, [hashtable]$Settings = @{}) {
    if ($Only -and $Only -notcontains $Name) { return }
    if ($Lang -eq 'en') { $File = $names[$File] }
    $profileDir = Join-Path $work "profile-$Name"
    Remove-Item $profileDir -Recurse -Force -ErrorAction SilentlyContinue
    $cfg = Join-Path $profileDir 'Rilux'
    New-Item -ItemType Directory -Force $cfg | Out-Null
    # Отдельное окно: не передавать файл уже запущенному Rilux.
    Set-Content (Join-Path $cfg 'multi-window') '' -Encoding ascii
    $kv = [ordered]@{ lang = $Lang; updates = 'false'; dark_mode = 'true'; strip = 'false'; info = 'false'; checker = 'true'; pixel = 'false'
        opacity = '1.000'; sort = 'name'; sort_rev = 'false'; slide_interval = '5'; confirm_delete = 'true'
        maximized = 'false'; window = '' }
    foreach ($k in $Settings.Keys) { $kv[$k] = $Settings[$k] }
    $ron = "{`n" + (($kv.GetEnumerator() | ForEach-Object { "    `"$($_.Key)`": `"$($_.Value)`"," }) -join "`n") + "`n}"
    [IO.File]::WriteAllText((Join-Path $cfg 'settings.ron'), $ron)

    $png = Join-Path $out "$Name.png"
    Remove-Item $png -ErrorAction SilentlyContinue
    $psi = New-Object Diagnostics.ProcessStartInfo $exe, ('"' + (Join-Path $demo $File) + '"')
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['APPDATA'] = $profileDir
    $psi.EnvironmentVariables['RILUX_CAPTURE'] = "$png|size=1600x1000;wait=2.5;$Steps"
    $p = [Diagnostics.Process]::Start($psi)
    if (-not $p.WaitForExit(30000)) { $p.Kill(); throw "Сцена $Name не завершилась" }
    if (-not (Test-Path $png)) { throw "Сцена $Name не сохранила кадр" }
    "  $Name.png"
}

"Кадры -> $out"
Invoke-Scene 'main'        'Горный закат.jpg'    'shot'                                         @{ strip = 'true' }
Invoke-Scene 'info'        'Северное сияние.jpg' 'shot'                                         @{ strip = 'true'; info = 'true' }
Invoke-Scene 'compare'     'Горный закат.jpg'    'act=Compare;wait=1.2;shot'
Invoke-Scene 'light'       'Фрактал.png'         'shot'                                         @{ dark_mode = 'false'; strip = 'true' }
Invoke-Scene 'transparent' 'Прозрачность.png'    'shot'
Invoke-Scene 'pixel'       'Пиксель-арт.png'     'zoom=26;wait=1;shot'                                       @{ pixel = 'true' }
Invoke-Scene 'print'       'Абстракция.jpg'      'act=Print;wait=0.4;print=all:4;wait=2.5;shot'
Invoke-Scene 'crop'        'Дюны.jpg'            'key=X;wait=0.8;click=813,964;wait=0.8;shot'
Invoke-Scene 'export'      'Северное сияние.jpg' 'act=SaveAs;wait=3;shot'
Invoke-Scene 'picks'       'Абстракция.jpg'      'key=M;wait=0.6;key=Right;wait=0.6;key=Right;wait=0.6;key=M;wait=0.6;key=Right;wait=0.6;key=Right;wait=0.6;key=Right;wait=0.6;key=M;wait=4;shot' @{ strip = 'true' }
Invoke-Scene 'menu'        'Дюны.jpg'            'more;wait=0.8;shot'                           @{ strip = 'true' }
$icon = Join-Path $work 'icon.png'
& $exe --write-icon $icon
"Оформление -> $docs"
python (Join-Path $PSScriptRoot 'frame.py') $out $docs $icon $Lang
if ($LASTEXITCODE -ne 0) { throw 'Не удалось оформить кадры' }
'Готово.'

