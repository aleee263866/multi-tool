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
  Win; Start-Sleep 5
  Write-Host "== $n =="
  foreach($w in $U::RootElement.FindAll('Children',[Windows.Automation.Condition]::TrueCondition)) {
    $p = (Get-Process -Id $w.Current.ProcessId -EA 0).Name
    if ($p -match 'StartMenu|SearchHost|ShellExp') {
      foreach($e in $w.FindAll('Descendants',[Windows.Automation.Condition]::TrueCondition)) { $t=$e.Current.Name; if($t -match 'Prova|Multi|ecent|ecommend|New') { Write-Host "  [$p] $($e.Current.ClassName) $($e.Current.AutomationId): $t" } }
    }
  }
  Foto $n
  Win; Start-Sleep 2
}
$d = "$env:LOCALAPPDATA\Programs\Prove"; ni -ItemType Directory -Force $d | Out-Null
$prog = [Environment]::GetFolderPath('Programs')
foreach($v in 1,2) { Add-Type -TypeDefinition "[assembly: System.Reflection.AssemblyVersion(`"$v.0.0.0`")] public class P$v { public static void Main(){ System.Threading.Thread.Sleep(1500); } }" -OutputAssembly "$d\v$v.exe" -OutputType WindowsApplication }
$sh = New-Object -ComObject WScript.Shell
function Lnk($n) { $l=$sh.CreateShortcut("$prog\Prova $n.lnk"); $l.TargetPath="$d\$n\Prova $n.exe"; $l.Description='x'; $l.Save() }
$nomi = 'Ferma','Scambio','Collegamento','Copia'
[Environment]::OSVersion.VersionString
Get-Process | ? { $_.MainWindowTitle } | % { "$($_.Name): $($_.MainWindowTitle)" }
Guarda 'inizio'
foreach($n in $nomi) { ni -ItemType Directory -Force "$d\$n" | Out-Null; cp "$d\v1.exe" "$d\$n\Prova $n.exe"; Lnk $n }
Start-Sleep 20
Guarda 'installate'
function Avvia { $a=(New-Object -ComObject Shell.Application).NameSpace('shell:AppsFolder'); foreach($i in $a.Items()) { if($i.Name -like 'Prova *'){ Write-Host "avvio $($i.Name) = $($i.Path)"; $i.InvokeVerb('open'); Start-Sleep 3 } } }
Avvia; Avvia
Start-Sleep 10
Guarda 'usate'
$x="$d\Scambio\Prova Scambio"; mv "$x.exe" "$x.vecchio"; cp "$d\v2.exe" "$x.nuovo"; mv "$x.nuovo" "$x.exe"; Start-Process "$x.exe" ; Start-Sleep 3; rm "$x.vecchio"
Lnk 'Collegamento'
cp -Force "$d\v2.exe" "$d\Copia\Prova Copia.exe"
Start-Sleep 25
Guarda 'aggiornate'
Get-ChildItem "$env:LOCALAPPDATA\Packages\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy" -Recurse -File -EA 0 | % { "$($_.FullName) $($_.Length) $($_.LastWriteTime)" }
$a=(New-Object -ComObject Shell.Application).NameSpace('shell:AppsFolder')
foreach($i in $a.Items()) { if($i.Name -like 'Prova *'){ $i.Name; foreach($k in 'System.DateCreated','System.DateModified','System.DateAccessed','System.ItemDate','System.AppUserModel.ID','System.Link.TargetParsingPath','System.AppUserModel.InstalledDate','System.Launcher.AppState','System.DateImported'){ "   $k = $($i.ExtendedProperty($k))" } } }
