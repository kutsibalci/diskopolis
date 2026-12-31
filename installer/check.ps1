# SPDX-License-Identifier: GPL-3.0-or-later
# Installs Diskopolis silently, looks at what it left behind, and removes it.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = "Stop"

$home_ = "$env:LOCALAPPDATA\Programs\Diskopolis"
$exe = "$home_\diskopolis.exe"
$links = @(
    "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Diskopolis.lnk",
    (Join-Path ([Environment]::GetFolderPath("Desktop")) "Diskopolis.lnk")
)
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Diskopolis"
$menus = "Directory", "Drive" | ForEach-Object { "HKCU:\Software\Classes\$_\shell\Diskopolis" }

function Check($what, $ok) {
    if (-not $ok) { throw "FAILED: $what" }
    Write-Host "ok: $what"
}

$p = Start-Process (Resolve-Path $Setup) "/S" -Wait -PassThru
Check "installer succeeds" ($p.ExitCode -eq 0)
Check "program is there" (Test-Path $exe)
$shell = New-Object -ComObject WScript.Shell
foreach ($l in $links) {
    Check "shortcut $l" ((Test-Path $l) -and ($shell.CreateShortcut($l).TargetPath -eq $exe))
}
Check "listed under Apps" ((Get-ItemProperty $entry).DisplayName -eq "Diskopolis")
Check "publisher survives as Unicode" ((Get-ItemProperty $entry).Publisher -eq "H$([char]0xFC)seyin Kutsi Balc$([char]0x131)")
foreach ($m in $menus) {
    Check "menu $m" ((Get-ItemProperty "$m\command")."(default)".StartsWith("`"$exe`" `"%1"))
}
$p = Start-Process $exe "--help" -Wait -PassThru
Check "program starts" ($p.ExitCode -eq 0)

# Saved scans must survive a silent uninstall.
$scan = "$env:LOCALAPPDATA\Diskopolis\history\test\1.scan"
New-Item -Force -ItemType File $scan | Out-Null
$settings = "$env:LOCALAPPDATA\Diskopolis\settings.txt"
Set-Content $settings "lang=tr"
Start-Process "$home_\uninstall.exe" "/S" -Wait
for ($i = 0; $i -lt 30 -and (Test-Path $home_); $i++) { Start-Sleep 1 }
foreach ($gone in @($home_, $entry, $settings) + $links + $menus) {
    Check "removed $gone" (-not (Test-Path $gone))
}
Check "saved scans kept" (Test-Path $scan)
