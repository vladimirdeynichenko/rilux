# Какое приложение реально откроет файл каждого формата (тот же API, что у Проводника).
Add-Type -Namespace Win32 -Name Assoc -MemberDefinition @'
[DllImport("shlwapi.dll", CharSet = CharSet.Unicode)]
public static extern int AssocQueryString(int flags, int str, string assoc, string extra, System.Text.StringBuilder outStr, ref uint len);
'@
function Get-Assoc([string]$ext, [int]$what) {
    $sb = New-Object System.Text.StringBuilder 1024; [uint32]$n = 1024
    if ([Win32.Assoc]::AssocQueryString(0, $what, $ext, 'open', $sb, [ref]$n) -eq 0) { $sb.ToString() } else { '' }
}
$exts = (Get-Item -LiteralPath 'Registry::HKEY_CURRENT_USER\Software\Rilux\Capabilities\FileAssociations').Property
$notRilux = @()
foreach ($e in $exts) {
    $cmd = Get-Assoc $e 1          # ASSOCSTR_COMMAND
    $name = Get-Assoc $e 4         # ASSOCSTR_FRIENDLYAPPNAME
    if ($cmd -notmatch 'Programs\\Rilux\\Rilux\.exe') { $notRilux += "$e ($name)" }
}
"Открываются в Rilux: $($exts.Count - $notRilux.Count) из $($exts.Count)"
'Не в Rilux: ' + ($notRilux -join ', ')
