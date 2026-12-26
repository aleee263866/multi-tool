# Il programma parte, mostra la finestra, resta acceso e legge un'immagine.
param([string]$exe)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path $exe).Path
New-Item -ItemType Directory -Force prova | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms

$p = Start-Process $exe -PassThru
Start-Sleep 6
$p.Refresh()
if ($p.HasExited) { throw "Si è chiuso da solo con codice $($p.ExitCode)" }
if ($p.MainWindowTitle -ne 'Multi-Tool') { throw "Finestra non trovata: '$($p.MainWindowTitle)'" }
$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
$i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($i)
$g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$i.Save("$PWD\prova\finestra.png")
Write-Host ("Aperta: {0:N1} MB privati" -f ($p.PrivateMemorySize64 / 1MB))
Stop-Process $p
Start-Sleep 1

# La finestra più piccola possibile, sullo scuro: qui la barra è più stretta
$cfg = "$env:LOCALAPPDATA\Multi-Tool\impostazioni.txt"
New-Item -ItemType Directory -Force (Split-Path $cfg) | Out-Null
Set-Content $cfg "tema=2`nfinestra=40,20,940,660,0"
$p = Start-Process $exe -PassThru
Start-Sleep 4
$g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$i.Save("$PWD\prova\piccola.png")

# Tasto destro su uno strumento: si apre il nostro menu, Esc lo chiude
Add-Type @'
using System; using System.Runtime.InteropServices;
public class Mano {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, UIntPtr e);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref System.Drawing.Point p);
    public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, ref RECT r);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@ -ReferencedAssemblies System.Drawing, System.Drawing.Primitives
$h = [Mano]::FindWindowW('MultiTool', [NullString]::Value)
if ($h -eq [IntPtr]::Zero) { throw 'Finestra non trovata per i clic' }
function Clic($x, $y, $giu, $su) {
    $q = New-Object System.Drawing.Point $x, $y
    [Mano]::ClientToScreen($h, [ref]$q) | Out-Null
    [Mano]::SetCursorPos($q.X, $q.Y) | Out-Null
    Start-Sleep -Milliseconds 200
    [Mano]::mouse_event($giu, 0, 0, 0, [UIntPtr]::Zero); [Mano]::mouse_event($su, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep 1
}
function Foto($nome) { $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $i.Save("$PWD\prova\$nome.png") }
function Aperto { [Mano]::FindWindowW('MultiToolFloat', [NullString]::Value) -ne [IntPtr]::Zero }
Clic 90 109 8 16
Foto 'menu'
if (-not (Aperto)) { throw 'Il menu del tasto destro non si apre' }
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep 1
if (Aperto) { throw 'Esc non chiude il menu' }
# Quello vicino all'orologio, chiuso con un clic altrove
[Mano]::PostMessageW($h, 0x8002, [IntPtr]::Zero, [IntPtr]0x205) | Out-Null
Start-Sleep 1
Foto 'orologio'
if (-not (Aperto)) { throw "Il menu vicino all'orologio non si apre" }
Clic 600 40 2 4
if (Aperto) { throw 'Un clic fuori non chiude il menu' }
# I pulsanti in basso a sinistra: Impostazioni, e gli altri tre col loro riquadro
$r = New-Object Mano+RECT
[Mano]::GetClientRect($h, [ref]$r) | Out-Null
Clic 31 ($r.B - 26) 2 4
Foto 'impostazioni'
foreach ($v in @(81, 'tema'), @(131, 'aggiornamenti'), @(181, 'ultimi file')) {
    Clic $v[0] ($r.B - 26) 2 4
    Foto $v[1]
    if (-not (Aperto)) { throw "Il riquadro '$($v[1])' non si apre" }
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep 1
    if (Aperto) { throw "Esc non chiude il riquadro '$($v[1])'" }
}
Stop-Process $p
Start-Sleep 1
Remove-Item $cfg

$p = Start-Process $exe -ArgumentList '--tray' -PassThru
Start-Sleep 8
$p.Refresh()
if ($p.HasExited) { throw 'Nascosto si è chiuso da solo' }
$prima = $p.TotalProcessorTime
Start-Sleep 5
$p.Refresh()
Write-Host ("Nascosta: {0:N1} MB privati, {1:N1} MB in uso, {2} ms di processore in 5 secondi" -f ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB), ($p.TotalProcessorTime - $prima).TotalMilliseconds)
Stop-Process $p

# Lettore di testo: gli stessi pacchetti che scarica il programma
$d = "$env:LOCALAPPDATA\Multi-Tool\componenti\lettore"
New-Item -ItemType Directory -Force $d, pacchetti | Out-Null
$src = Get-Content src/job.rs -Raw
foreach ($m in [regex]::Matches($src, '"(https://files\.pythonhosted\.org/[^"]+)", "([0-9a-f]{64})"')) {
    $z = "pacchetti\p.zip"
    Invoke-WebRequest $m.Groups[1].Value -OutFile $z
    if ((Get-FileHash $z).Hash -ne $m.Groups[2].Value) { throw "Impronta diversa: $($m.Groups[1].Value)" }
    Expand-Archive $z pacchetti -Force
}
$nomi = @{ 'PP-OCRv6_det_small.onnx' = 'righe.onnx'; 'PP-OCRv6_rec_small.onnx' = 'lettere.onnx' }
Get-ChildItem pacchetti -Recurse -Include *.onnx, onnxruntime.dll, msvcp140.dll, msvcp140_1.dll, vcruntime140.dll, vcruntime140_1.dll | ForEach-Object {
    $n = if ($nomi[$_.Name]) { $nomi[$_.Name] } else { $_.Name }
    Copy-Item $_.FullName "$d\$n" -Force
}
foreach ($f in Get-ChildItem prove/testo/*.png) {
    $o = New-TemporaryFile
    $t = Measure-Command { $q = Start-Process $exe -ArgumentList '--leggi', "`"$($f.FullName)`"" -PassThru -Wait -RedirectStandardOutput $o }
    $letto = ((Get-Content $o -Raw -Encoding utf8) -replace '\s+', ' ').Trim()
    $giusto = ((Get-Content ($f.FullName -replace 'png$', 'txt') -Raw -Encoding utf8) -replace '\s+', ' ').Trim()
    if ($q.ExitCode -ne 0 -or $letto -ne $giusto) { throw "$($f.Name): codice $($q.ExitCode)`nletto:  $letto`ngiusto: $giusto" }
    Write-Host ("{0}: letto senza errori in {1:N1} s" -f $f.Name, $t.TotalSeconds)
}
