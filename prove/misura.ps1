# Solo per la prova: CPU prima e dopo, e i fotogrammi saltati sarebbero stati identici?
param([string]$prima, [string]$dopo, [string]$spia)
$ErrorActionPreference = 'Stop'
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force | Out-Null } catch { Write-Host "Risoluzione: $_" }
Start-Sleep 2
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class Mano {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, UIntPtr e);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref System.Drawing.Point p);
    [DllImport("winmm.dll")] public static extern uint timeBeginPeriod(uint p);
}
'@ -ReferencedAssemblies System.Drawing, System.Drawing.Primitives
[Mano]::timeBeginPeriod(1) | Out-Null
$cfg = "$env:LOCALAPPDATA\Multi-Tool\impostazioni.txt"
New-Item -ItemType Directory -Force (Split-Path $cfg) | Out-Null
function Dove($x, $y) { $q = New-Object System.Drawing.Point $x, $y; [Mano]::ClientToScreen($script:h, [ref]$q) | Out-Null; [Mano]::SetCursorPos($q.X, $q.Y) | Out-Null }
function Clic { [Mano]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Mano]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
function Apri($exe, $max) {
    Set-Content $cfg "tema=2`nfinestra=40,20,940,660,$max"
    $script:p = Start-Process (Resolve-Path $exe).Path -PassThru
    Start-Sleep 7
    $script:h = [Mano]::FindWindowW('MultiTool', [NullString]::Value)
    [Mano]::SetForegroundWindow($script:h) | Out-Null
    [Mano]::SetCursorPos(1915, 5) | Out-Null
    Start-Sleep 2
}
function Misura($nome, [scriptblock]$fai) {
    $script:p.Refresh(); $c0 = $script:p.TotalProcessorTime
    $w = [Diagnostics.Stopwatch]::StartNew(); & $fai; $sec = $w.Elapsed.TotalSeconds
    $script:p.Refresh()
    Write-Host ("== {0}: CPU {1:N1}% di un core" -f $nome, (($script:p.TotalProcessorTime - $c0).TotalSeconds / $sec * 100))
}
foreach ($max in 0, 1) {
    foreach ($v in @(@('prima', $prima), @('dopo', $dopo))) {
        Apri $v[1] $max
        Misura "$($v[0]) max=$max mouse in cerchio" {
            $w = [Diagnostics.Stopwatch]::StartNew(); $k = 0
            while ($w.Elapsed.TotalSeconds -lt 30) { $k++; Dove ([int](500 + 250 * [Math]::Cos($k / 25))) ([int](330 + 200 * [Math]::Sin($k / 25))); Start-Sleep -Milliseconds 8 }
        }
        Misura "$($v[0]) max=$max mouse su una zona vuota" {
            $w = [Diagnostics.Stopwatch]::StartNew(); $k = 0
            while ($w.Elapsed.TotalSeconds -lt 15) { $k++; Dove (600 + $k % 80) 600; Start-Sleep -Milliseconds 8 }
        }
        Stop-Process $script:p; Start-Sleep 2
    }
}
# La spia: ogni schermata della barra, poi le Impostazioni, col mouse passato dappertutto
$env:MT_CHECK = "$PWD\spia.txt"
Apri $spia 0
function Passa { for ($y = 6; $y -lt 620; $y += 23) { for ($x = 4; $x -lt 924; $x += 17) { Dove $x $y; Start-Sleep -Milliseconds 4 } }; Dove 600 600; Start-Sleep -Milliseconds 300 }
Passa
for ($c = 75; $c -lt 580; $c += 33) { Dove 90 $c; Start-Sleep -Milliseconds 150; Clic; Start-Sleep -Milliseconds 700; Passa }
Dove 27 595; Clic; Start-Sleep 1; Passa
Stop-Process $script:p
$r = @(Get-Content spia.txt)
$bad = @($r | Where-Object { $_ -notmatch '^0 0 ' })
Write-Host "== fotogrammi saltati e ricontrollati: $($r.Count), diversi: $($bad.Count)"
$bad | ForEach-Object { $f = $_ -split ' '; "pagina $($f[2])" } | Group-Object | ForEach-Object { Write-Host "   $($_.Name): $($_.Count)" }
$bad | Select-Object -First 40 | ForEach-Object { Write-Host "   $_" }
Write-Host "schermate viste: $(($r | ForEach-Object { ($_ -split ' ')[2] } | Sort-Object -Unique) -join ',')"
Remove-Item $cfg
