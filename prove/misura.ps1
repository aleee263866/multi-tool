# Solo per la misura: CPU, memoria e tempo di un fotogramma.
param([string]$exe)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path $exe).Path
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force | Out-Null } catch { Write-Host "Risoluzione non cambiata: $_" }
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
Write-Host "Schermo: $([System.Windows.Forms.SystemInformation]::VirtualScreen), processori: $env:NUMBER_OF_PROCESSORS"
Get-CimInstance Win32_VideoController | ForEach-Object { Write-Host "Scheda video: $($_.Name)" }
$log = "$PWD\fotogrammi.txt"
$env:MT_BENCH = $log
$cfg = "$env:LOCALAPPDATA\Multi-Tool\impostazioni.txt"
New-Item -ItemType Directory -Force (Split-Path $cfg) | Out-Null

function Righe { if (Test-Path $log) { @(Get-Content $log).Count } else { 0 } }
function Misura($nome, [scriptblock]$fai) {
    $p.Refresh(); $c0 = $p.TotalProcessorTime; $n0 = Righe
    $w = [Diagnostics.Stopwatch]::StartNew()
    & $fai
    $sec = $w.Elapsed.TotalSeconds
    $p.Refresh(); $cpu = ($p.TotalProcessorTime - $c0).TotalSeconds / $sec * 100
    $r = @(Get-Content $log -ErrorAction SilentlyContinue | Select-Object -Skip $n0)
    $extra = ''
    if ($r.Count) {
        $f = @($r | ForEach-Object { [int]($_ -split ' ')[0] } | Sort-Object)
        $b = @($r | ForEach-Object { [int]($_ -split ' ')[1] } | Sort-Object)
        $s = ($r[-1] -split ' ')
        $extra = "fotogrammi {0} ({1:N0}/s), disegno mediano {2:N2} ms, al 95% {3:N2} ms, copia a schermo {4:N2} ms, finestra {5}x{6}" -f $r.Count, ($r.Count / $sec), ($f[[int]($f.Count/2)]/1000), ($f[[int](($f.Count-1)*0.95)]/1000), ($b[[int]($b.Count/2)]/1000), $s[2], $s[3]
    }
    Write-Host ("== {0}: CPU {1:N1}% di un core; privata {2:N1} MB, in RAM {3:N1} MB; {4}" -f $nome, $cpu, ($p.PrivateMemorySize64/1MB), ($p.WorkingSet64/1MB), $extra)
}
function Dove($x, $y) { $q = New-Object System.Drawing.Point $x, $y; [Mano]::ClientToScreen($h, [ref]$q) | Out-Null; [Mano]::SetCursorPos($q.X, $q.Y) | Out-Null }
function Clic { [Mano]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Mano]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }

foreach ($giro in @(@('finestra normale 940x660', "tema=2`nfinestra=40,20,940,660,0"), @('finestra a tutto schermo', "tema=2`nfinestra=40,20,940,660,1"))) {
    Write-Host "#### $($giro[0])"
    Set-Content $cfg $giro[1]
    $p = Start-Process $exe -PassThru
    Start-Sleep 8
    $h = [Mano]::FindWindowW('MultiTool', [NullString]::Value)
    [Mano]::SetForegroundWindow($h) | Out-Null
    [Mano]::SetCursorPos(1915, 5) | Out-Null
    Start-Sleep 3
    Misura 'aperta e ferma' { Start-Sleep 10 }
    Misura 'mouse che gira senza fermarsi' {
        $w = [Diagnostics.Stopwatch]::StartNew(); $k = 0
        while ($w.Elapsed.TotalSeconds -lt 8) { $k++; Dove ([int](500 + 250 * [Math]::Cos($k / 25))) ([int](330 + 200 * [Math]::Sin($k / 25))); Start-Sleep -Milliseconds 8 }
    }
    Misura 'cambio di schermata ogni mezzo secondo' {
        for ($k = 0; $k -lt 16; $k++) { Dove 90 (109 + 36 * ($k % 5)); Start-Sleep -Milliseconds 100; Clic; Start-Sleep -Milliseconds 400 }
    }
    Dove 90 109; Clic; Start-Sleep 1

    # Trascinamento vero di un file da un'altra finestra
    Set-Content "$PWD\trascinami.txt" 'x'
    $src = @"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
`$f = New-Object System.Windows.Forms.Form
`$f.StartPosition = 'Manual'; `$f.Location = '1500,100'; `$f.Size = '300,200'; `$f.TopMost = `$true; `$f.Text = 'sorgente'
`$f.Add_MouseDown({ `$d = New-Object System.Windows.Forms.DataObject; `$l = New-Object System.Collections.Specialized.StringCollection; [void]`$l.Add('$PWD\trascinami.txt'); `$d.SetFileDropList(`$l); [void]`$f.DoDragDrop(`$d, 'Copy') })
[System.Windows.Forms.Application]::Run(`$f)
"@
    Set-Content "$PWD\sorgente.ps1" $src
    $q = Start-Process powershell -ArgumentList '-STA', '-File', "$PWD\sorgente.ps1" -PassThru -WindowStyle Hidden
    Start-Sleep 5
    [Mano]::SetCursorPos(1650, 200) | Out-Null; Start-Sleep -Milliseconds 300
    [Mano]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300
    for ($k = 0; $k -lt 20; $k++) { [Mano]::SetCursorPos(1650 - 5 * $k, 200) | Out-Null; Start-Sleep -Milliseconds 20 }
    Dove 500 300; Start-Sleep -Milliseconds 200; Dove 510 305; Start-Sleep 1
    Misura 'file tenuto sopra la finestra, mouse fermo' { Start-Sleep 8 }
    $g = [System.Drawing.Bitmap]::new(1920, 1080); [System.Drawing.Graphics]::FromImage($g).CopyFromScreen(0, 0, 0, 0, $g.Size)
    $small = New-Object System.Drawing.Bitmap $g, 640, 360; $m = New-Object IO.MemoryStream; $small.Save($m, [System.Drawing.Imaging.ImageFormat]::Jpeg)
    Write-Host "FOTO $([Convert]::ToBase64String($m.ToArray()))"
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    [Mano]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep 1
    Stop-Process $q
    Stop-Process $p
    Start-Sleep 2
}
Remove-Item $cfg
Write-Host "#### vicino all'orologio"
$p = Start-Process $exe -ArgumentList '--tray' -PassThru
Start-Sleep 15
Misura 'nascosta, ferma' { Start-Sleep 30 }
Stop-Process $p
