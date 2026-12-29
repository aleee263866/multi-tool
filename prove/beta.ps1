# La beta parte accanto al programma pubblicato, e consuma quanto lui.
param([string]$beta, [string]$vera)
$ErrorActionPreference = 'Stop'
$beta = (Resolve-Path $beta).Path
$vera = (Resolve-Path $vera).Path
New-Item -ItemType Directory -Force prova | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public class Mano {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, UIntPtr e);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref System.Drawing.Point p);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@ -ReferencedAssemblies System.Drawing, System.Drawing.Primitives
$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
$i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($i)
function Foto($nome) { $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $i.Save("$PWD\prova\$nome.png") }
function Punto($h, $x, $y) {
    $q = New-Object System.Drawing.Point $x, $y
    [Mano]::ClientToScreen($h, [ref]$q) | Out-Null
    [Mano]::SetCursorPos($q.X, $q.Y) | Out-Null
}
function Clic($h, $x, $y) {
    Punto $h $x $y; Start-Sleep -Milliseconds 200
    [Mano]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Mano]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}
function Misura($exe, $classe, $nome) {
    $p = Start-Process $exe -PassThru
    Start-Sleep 8
    $p.Refresh()
    if ($p.HasExited) { throw "$nome si è chiuso da solo con codice $($p.ExitCode)" }
    $h = [Mano]::FindWindowW($classe, [NullString]::Value)
    if ($h -eq [IntPtr]::Zero) { throw "$nome non ha la finestra" }
    [Mano]::SetForegroundWindow($h) | Out-Null
    $p.Refresh(); $m = $p.PrivateMemorySize64 / 1MB
    $c = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 10; $p.Refresh()
    $fermo = ($p.TotalProcessorTime.TotalMilliseconds - $c) / 100
    $c = $p.TotalProcessorTime.TotalMilliseconds
    $t = [Diagnostics.Stopwatch]::StartNew(); $n = 0
    while ($t.ElapsedMilliseconds -lt 10000) { Punto $h (40 + $n % 160) (150 + $n % 420); $n += 7; Start-Sleep -Milliseconds 15 }
    $p.Refresh()
    $mosso = ($p.TotalProcessorTime.TotalMilliseconds - $c) / ($t.ElapsedMilliseconds / 100)
    Stop-Process $p; Start-Sleep 1
    "| {0} | {1:N2} MB | {2:N1} MB | {3:N1}% | {4:N1}% |" -f $nome, ((Get-Item $exe).Length / 1MB), $m, $fermo, $mosso
}
$righe = @('| | File | Memoria | CPU ferma | CPU col mouse |', '|---|---|---|---|---|')
$righe += Misura $vera 'MultiTool' 'Pubblicata'
$righe += Misura $beta 'MultiToolBeta' 'Beta'
$righe | Set-Content prova\consumi.md -Encoding utf8
$righe | Write-Host

# Insieme: nessuna delle due chiude o richiama l'altra
$a = Start-Process $vera -PassThru; Start-Sleep 4
$c = Start-Process $beta -PassThru; Start-Sleep 6
$a.Refresh(); $c.Refresh()
if ($a.HasExited -or $c.HasExited) { throw 'Le due copie non restano aperte insieme' }
$h = [Mano]::FindWindowW('MultiToolBeta', [NullString]::Value)
[Mano]::SetForegroundWindow($h) | Out-Null
Start-Sleep 1
Clic $h 68 562; Start-Sleep 8; Foto 'avvio'
Clic $h 68 593; Start-Sleep 2; Clic $h 561 259; Start-Sleep 60; Foto 'aggiorna'
$c.Refresh()
if ($c.HasExited) { throw "La beta si è chiusa durante la prova con codice $($c.ExitCode)" }
Stop-Process $a, $c
