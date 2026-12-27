param([string]$caso)
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace W -Name K -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte a, byte b, uint c, IntPtr d); [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[W.K]::SetProcessDPIAware() | Out-Null
$U = [Windows.Automation.AutomationElement]
function Win { [W.K]::keybd_event(0x5B,0,0,[IntPtr]::Zero); Start-Sleep -Milliseconds 80; [W.K]::keybd_event(0x5B,0,2,[IntPtr]::Zero) }
function Foto($n) {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width,$b.Height; $g=[Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location,[Drawing.Point]::Empty,$b.Size)
  $j = New-Object Drawing.Bitmap $i,([int]($b.Width*0.6)),([int]($b.Height*0.6)); $m = New-Object IO.MemoryStream; $j.Save($m,[Drawing.Imaging.ImageFormat]::Jpeg)
  Write-Host "FOTO $n"; $s=[Convert]::ToBase64String($m.ToArray()); for($k=0;$k -lt $s.Length;$k+=4000){Write-Host ("B64 "+$s.Substring($k,[Math]::Min(4000,$s.Length-$k)))}; Write-Host 'FINE'
}
function Guarda($n) {
  Stop-Process -Name wsl,WindowsTerminal,OpenConsole -Force -EA 0
foreach($k in 1..4) { Win; Start-Sleep 4 }
  Win; Start-Sleep 3; Foto "$caso-$n-a"; Win; Start-Sleep 3; Foto "$caso-$n-b"
}
$d = "$env:LOCALAPPDATA\Programs\Prove"; ni -ItemType Directory -Force $d | Out-Null
$prog = [Environment]::GetFolderPath('Programs')
foreach($v in 1,2) { Add-Type -TypeDefinition "[assembly: System.Reflection.AssemblyVersion(`"$v.0.0.0`")] public class P$v { public static void Main(){ System.Threading.Thread.Sleep(1500); } }" -OutputAssembly "$d\v$v.exe" -OutputType WindowsApplication }
$sh = New-Object -ComObject WScript.Shell
function Lnk($n) { $l=$sh.CreateShortcut("$prog\Prova $n.lnk"); $l.TargetPath="$d\$n\Prova $n.exe"; $l.Description='x'; $l.Save() }
New-Item 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' -Force | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' DisablePrivacyExperience 1 -Type DWord
foreach($k in 1..4){ [System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 2 }
Stop-Process -Name wsl,WWAHost,WindowsTerminal,OpenConsole -Force -EA 0
Add-Type -Namespace W -Name R -MemberDefinition '[DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] public static extern bool ReplaceFile(string a,string b,string c,uint f,IntPtr d,IntPtr e);'
function Metti($n) { ni -ItemType Directory -Force "$d\$n" | Out-Null; cp "$d\v1.exe" "$d\$n\Prova $n.exe"; Lnk $n; Start-Sleep 4 }
$mt = "$env:LOCALAPPDATA\Programs\Multi-Tool\Multi-Tool"
Win; Start-Sleep 3; Win; Start-Sleep 2
if($caso -like 'vera*') {
  foreach($v in '1.5.8','1.5.9') { Invoke-WebRequest "https://github.com/aleee263866/multi-tool/releases/download/v$v/Multi-Tool-Installa.exe" -OutFile "$env:TEMP\Multi-Tool-Installa-$v.exe" -UseBasicParsing }
  Start-Process "$env:TEMP\Multi-Tool-Installa-1.5.8.exe" '--installa --zitto' -Wait; Start-Sleep 4
} else { Metti 'Caso' }
Metti 'Uno'; Metti 'Due'
Start-Sleep 10
Guarda 'prima'
$x="$d\Caso\Prova Caso"
switch($caso) {
  'scambio' { mv "$x.exe" "$x.vecchio"; cp "$d\v2.exe" "$x.nuovo"; mv "$x.nuovo" "$x.exe"; Start-Process "$x.exe"; Start-Sleep 3; rm "$x.vecchio" }
  'lento' { mv "$x.exe" "$x.vecchio"; Start-Sleep 3; cp "$d\v2.exe" "$x.exe"; Start-Process "$x.exe"; Start-Sleep 3; rm "$x.vecchio" }
  'collegamento' { Lnk 'Caso' }
  'replace' { cp "$d\v2.exe" "$x.nuovo"; [W.R]::ReplaceFile("$x.exe","$x.nuovo","$x.vecchio",0,[IntPtr]::Zero,[IntPtr]::Zero); Start-Process "$x.exe"; Start-Sleep 3; rm "$x.vecchio" }
  'vera-app' { $p=Start-Process "$mt.exe" '--tray' -PassThru; Start-Sleep 3; cp "$env:TEMP\Multi-Tool-Installa-1.5.9.exe" "$mt.nuovo"; mv "$mt.exe" "$mt.vecchio"; mv "$mt.nuovo" "$mt.exe"; $p | Stop-Process; Start-Process "$mt.exe" '--aggiornato 0'; Start-Sleep 5; ls (Split-Path $mt) | % { "$($_.Name) $($_.Length)" } }
  'vera-installa' { Start-Process "$env:TEMP\Multi-Tool-Installa-1.5.9.exe" '--installa --zitto' -Wait }
}
Start-Sleep 20
Guarda 'dopo'
Start-Sleep 25
Guarda 'poi'
