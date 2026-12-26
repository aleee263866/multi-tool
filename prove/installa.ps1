# Chi usa la 1.4.4 da un file solo installa questa versione, ritrova tutto e poi la disinstalla.
param([string]$exe)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path $exe).Path
New-Item -ItemType Directory -Force prova | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
$i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($i)
function Foto($nome) { $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $i.Save("$PWD\prova\$nome.png") }
function Deve($vero, $cosa) { if (-not $vero) { Foto 'errore'; throw $cosa }; Write-Host "ok: $cosa" }
function Accesi { @(Get-Process | Where-Object { $_.Name -like 'Multi-Tool*' }) }
# Aspetta che una cosa diventi vera, senza dormire più del necessario
function Aspetta($che, $secondi = 25) { $t = Get-Date; while (-not (& $che) -and ((Get-Date) - $t).TotalSeconds -lt $secondi) { Start-Sleep -Milliseconds 250 }; [bool](& $che) }

$mio = "$env:LOCALAPPDATA\Programs\Multi-Tool\Multi-Tool.exe"
$dati = "$env:LOCALAPPDATA\Multi-Tool"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$voce = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Multi-Tool'
$start = "$([Environment]::GetFolderPath('Programs'))\Multi-Tool.lnk"
$invia = "$([Environment]::GetFolderPath('SendTo'))\Multi-Tool.lnk"
$sh = New-Object -ComObject WScript.Shell

# Com'è messo chi ha la 1.4.4: acceso, con le sue sezioni, un componente e i due interruttori
$da = "$env:RUNNER_TEMP\scaricati"
New-Item -ItemType Directory -Force $da, "$dati\componenti" | Out-Null
Invoke-WebRequest 'https://github.com/aleee263866/multi-tool/releases/download/v1.4.4/Multi-Tool.exe' -OutFile "$da\Multi-Tool.exe"
Set-Content "$dati\impostazioni.txt" "tema=2`ncolore=1`nstrumenti=1,0,2,11,3|4,5,6,7|13,8,9`nsezioni=Mie|Schermo|Computer"
Set-Content "$dati\componenti\prova.bin" 'x'
New-Item $run -Force -ErrorAction SilentlyContinue | Out-Null
Set-ItemProperty $run 'Multi-Tool' "`"$da\Multi-Tool.exe`" --tray"
$l = $sh.CreateShortcut($invia); $l.TargetPath = "$da\Multi-Tool.exe"; $l.Save()
Start-Process "$da\Multi-Tool.exe"
Start-Sleep 4

Copy-Item $exe "$da\Multi-Tool-Installa (1).exe"
Start-Process "$da\Multi-Tool-Installa (1).exe"
Deve (Aspetta { (Accesi).MainWindowTitle -contains 'Installa Multi-Tool' }) "si apre la finestrella"
Start-Sleep 1
Foto 'installa'
Deve (-not (Test-Path $mio)) 'senza premere Installa non succede niente'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep -Milliseconds 700
Foto 'installa-lavora'
Deve (Aspetta { $a = Accesi; $a.Count -eq 1 -and $a[0].Path -eq $mio }) 'la vecchia si chiude e parte quella installata'
Start-Sleep 2
Foto 'installata'
Deve ((Get-FileHash $mio).Hash -eq (Get-FileHash $exe).Hash) 'il file installato è quello giusto'
Deve ((Get-Content "$dati\impostazioni.txt") -contains 'sezioni=Mie|Schermo|Computer') 'le impostazioni sono rimaste'
Deve (Test-Path "$dati\componenti\prova.bin") 'i componenti sono rimasti'
Deve ((Get-ItemProperty $run).'Multi-Tool' -eq "`"$mio`" --tray") 'Parte con Windows apre quella installata'
Deve ($sh.CreateShortcut($start).TargetPath -eq $mio) 'è nel menu Start'
Deve ($sh.CreateShortcut($invia).TargetPath -eq $mio) 'Invia a apre quella installata'
$e = Get-ItemProperty $voce
Deve ($e.DisplayVersion -eq (Get-Item $exe).VersionInfo.ProductVersion -and $e.EstimatedSize -gt 1000) 'è tra le app installate, con versione e peso'
Deve (@(Get-ChildItem (Split-Path $mio)).Count -eq 1) "nella cartella c'è solo il programma"

# Installarla di nuovo non fa danni
$p = Start-Process "$da\Multi-Tool-Installa (1).exe" '--zitto' -PassThru -Wait
Deve ($p.ExitCode -eq 0 -and (Accesi).Count -eq 1) 'installarla due volte non fa niente'

# Come fa Windows da App installate
Start-Process $mio '--disinstalla'
Deve (Aspetta { (Accesi).MainWindowTitle -contains 'Disinstalla Multi-Tool' }) 'chiede prima di disinstallare'
Start-Sleep 1
Foto 'disinstalla'
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Deve ((Aspetta { (Accesi).Count -eq 1 }) -and (Test-Path $mio)) 'Esc cambia idea e resta tutto'
# Senza dire altro i dati restano, e reinstallandola si ritrova tutto
cmd /c $e.QuietUninstallString
Deve (Aspetta { -not (Test-Path (Split-Path $mio)) }) 'il programma non c''è più'
Deve ((Get-Content "$dati\impostazioni.txt") -contains 'sezioni=Mie|Schermo|Computer') 'le impostazioni restano'
Deve (Test-Path "$dati\componenti\prova.bin") 'i componenti restano'
foreach ($x in $start, $invia, $voce) { Deve (-not (Test-Path $x)) "non resta $x" }
Deve (-not (Get-ItemProperty $run).'Multi-Tool') 'non parte più con Windows'
$p = Start-Process "$da\Multi-Tool-Installa (1).exe" '--installa --zitto' -PassThru -Wait
Deve ($p.ExitCode -eq 0 -and (Test-Path $mio)) 'si reinstalla'
Deve ((Get-ItemProperty $run).'Multi-Tool' -eq "`"$mio`" --tray") 'Parte con Windows è di nuovo acceso'
Deve ($sh.CreateShortcut($invia).TargetPath -eq $mio) 'Invia a è di nuovo acceso'

# Scegliendo "Elimina tutto" non resta niente
Start-Process $mio '--disinstalla'
Deve (Aspetta { (Accesi).MainWindowTitle -contains 'Disinstalla Multi-Tool' }) 'chiede cosa tenere'
Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait('{DOWN}')
Start-Sleep -Milliseconds 500
Foto 'disinstalla-tutto'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Deve (Aspetta { -not (Test-Path $dati) }) 'impostazioni e componenti sono andati via'
Start-Sleep 2
Foto 'disinstallata'
# Il programma può cancellarsi solo quando la finestrella si chiude
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Deve (Aspetta { -not (Test-Path (Split-Path $mio)) }) 'chiusa la finestrella va via anche il programma'
Deve ((Accesi).Count -eq 0) 'non resta niente di acceso'
foreach ($x in $dati, $start, $invia, $voce) { Deve (-not (Test-Path $x)) "non resta $x" }
Deve (-not (Get-ItemProperty $run).'Multi-Tool') 'non parte più con Windows'
Deve (Test-Path "$da\Multi-Tool.exe") 'il file di prima non è stato toccato'
