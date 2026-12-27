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
Add-Type -Namespace W -Name M -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint d,IntPtr e);'
function Aperto { $i=New-Object Drawing.Bitmap 1,1; $g=[Drawing.Graphics]::FromImage($i); $r=$true; foreach($y in 180,383,640){ $g.CopyFromScreen(212,$y,0,0,$i.Size); $c=$i.GetPixel(0,0); if($c.R -lt 225 -or $c.G -lt 225 -or $c.B -lt 225){$r=$false} }; $r }
function Menu($su) { foreach($k in 1..4) { if((Aperto) -eq $su){return}; Win; Start-Sleep 2 }; Write-Host "MENU NON VA $su" }
function Guarda($n) {
  Stop-Process -Name wsl,WindowsTerminal,OpenConsole -Force -EA 0
  Menu $true; Start-Sleep 2; Menu $false; Start-Sleep 4; Menu $true; Start-Sleep 3; Foto "$caso-$n-a"; Menu $false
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
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential,Pack=4)] public struct PK { public Guid g; public uint p; }
[StructLayout(LayoutKind.Explicit,Size=24)] public struct PV { [FieldOffset(0)] public ushort vt; [FieldOffset(8)] public short b; [FieldOffset(16)] public long z; }
[ComImport,Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] public interface IPS { void GetCount(out uint c); void GetAt(uint i,out PK k); void GetValue(ref PK k,out PV v); void SetValue(ref PK k,ref PV v); void Commit(); }
public static class Prop { [DllImport("shell32.dll",CharSet=CharSet.Unicode,PreserveSig=false)] static extern void SHGetPropertyStoreFromParsingName(string p,IntPtr b,uint f,ref Guid r,[MarshalAs(UnmanagedType.Interface)] out IPS s);
 public static string Escludi(string f){ var r=typeof(IPS).GUID; IPS s; SHGetPropertyStoreFromParsingName(f,IntPtr.Zero,2,ref r,out s); var k=new PK{g=new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"),p=8}; var v=new PV{vt=11,b=-1}; s.SetValue(ref k,ref v); s.Commit(); PV o; s.GetValue(ref k,out o); Marshal.ReleaseComObject(s); return o.vt+" "+o.b; } }
'@
function Metti($n) { ni -ItemType Directory -Force "$d\$n" | Out-Null; cp "$d\v1.exe" "$d\$n\Prova $n.exe"; Lnk $n; Start-Sleep 4 }
$mt = "$env:LOCALAPPDATA\Programs\Multi-Tool\Multi-Tool"
Menu $true; Start-Sleep 2; Menu $false
if($caso -like 'vera*') {
  foreach($v in '1.5.8','1.5.9') { Invoke-WebRequest "https://github.com/aleee263866/multi-tool/releases/download/v$v/Multi-Tool-Installa.exe" -OutFile "$env:TEMP\Multi-Tool-Installa-$v.exe" -UseBasicParsing }
  Start-Process "$env:TEMP\Multi-Tool-Installa-1.5.8.exe" '--installa --zitto' -Wait; Start-Sleep 4
} elseif($caso -ne 'date') { Metti 'Caso' }
if($caso -ne 'date') { Metti 'Uno' }
Start-Sleep 35
Guarda 'prima'
$x="$d\Caso\Prova Caso"
if($caso -like 'escludi*') {
  if($caso -eq 'escludi-dopo') { [Prop]::Escludi("$prog\Prova Caso.lnk") }
  else { ni -ItemType Directory -Force "$d\Zitta" | Out-Null; cp "$d\v1.exe" "$d\Zitta\Prova Zitta.exe"; $l=$sh.CreateShortcut("$d\Prova Zitta.lnk"); $l.TargetPath="$d\Zitta\Prova Zitta.exe"; $l.Save(); [Prop]::Escludi("$d\Prova Zitta.lnk"); mv "$d\Prova Zitta.lnk" "$prog\" }
  Start-Sleep 5; Metti 'Spia'; Start-Sleep 30; Guarda 'dopo'; Start-Sleep 20; Guarda 'poi'; exit 0
}
Stop-Service w32time -Force -EA 0
$giorni = if($caso -match '^gg(\d+)'){[int]$Matches[1]}else{20}; $ora=Get-Date; Set-Date ($ora.AddDays($giorni)) | Out-Null
Stop-Process -Name StartMenuExperienceHost -Force; Start-Sleep 4
Guarda 'usato'
function Date($q) { $f=if($caso -like 'vera*'){"$mt.exe"}else{"$x.exe"}; $i=gi $f; Write-Host "$q exe crea $($i.CreationTime) scrive $($i.LastWriteTime)" }
Date 'prima'
switch($caso) {
  'ricrea' { rm "$prog\Prova Caso.lnk"; Start-Sleep 12; Lnk 'Caso' }
  'assente' { mv "$x.exe" "$x.vecchio"; Menu $true; Start-Sleep 5; Menu $false; Start-Sleep 12; cp "$d\v2.exe" "$x.exe" }
  'nuovo' { [IO.File]::WriteAllBytes("$x.nuovo",[IO.File]::ReadAllBytes("$d\v2.exe")); mv "$x.exe" "$x.vecchio"; mv "$x.nuovo" "$x.exe"; (gi "$x.exe").CreationTime=Get-Date; Start-Process "$x.exe"; Start-Sleep 3; rm "$x.vecchio" }
  'scambio' { mv "$x.exe" "$x.vecchio"; [IO.File]::WriteAllBytes("$x.nuovo",[IO.File]::ReadAllBytes("$d\v2.exe")); mv "$x.nuovo" "$x.exe"; Start-Process "$x.exe"; Start-Sleep 3; rm "$x.vecchio" }
  'avvio' { Start-Process "$x.exe" }
  'lento' { mv "$x.exe" "$x.vecchio"; Start-Sleep 3; cp "$d\v2.exe" "$x.exe"; Start-Process "$x.exe"; Start-Sleep 3; rm "$x.vecchio" }
  'collegamento' { Lnk 'Caso' }
  'replace' { cp "$d\v2.exe" "$x.nuovo"; [W.R]::ReplaceFile("$x.exe","$x.nuovo","$x.vecchio",0,[IntPtr]::Zero,[IntPtr]::Zero); Start-Process "$x.exe"; Start-Sleep 3; rm "$x.vecchio" }
  'vera-app' { $p=Start-Process "$mt.exe" '--tray' -PassThru; Start-Sleep 3; [IO.File]::WriteAllBytes("$mt.nuovo",[IO.File]::ReadAllBytes("$env:TEMP\Multi-Tool-Installa-1.5.9.exe")); mv "$mt.exe" "$mt.vecchio"; mv "$mt.nuovo" "$mt.exe"; $p | Stop-Process; Start-Process "$mt.exe" '--aggiornato 0'; Start-Sleep 5; ls (Split-Path $mt) | % { "$($_.Name) $($_.Length)" } }
  'vera-installa' { Start-Process "$env:TEMP\Multi-Tool-Installa-1.5.9.exe" '--installa --zitto' -Wait }
}
Date 'dopo'
if($caso -notlike 'gg*'){ Metti 'Spia' }
Start-Sleep 35
Guarda 'dopo'
Start-Sleep 30
Guarda 'poi'
Set-Date ((Get-Date).AddDays(-$giorni)) | Out-Null
