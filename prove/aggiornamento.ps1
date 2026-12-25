# Prova l'aggiornamento vero su un Windows vero, con un finto GitHub in casa.
# Servono due copie compilate con MULTITOOL_RELEASES=https://localhost/rel: la vecchia e la nuova.
param([string]$vecchia, [string]$nuova, [string]$versione)
$ErrorActionPreference = 'Stop'
$s = "$env:RUNNER_TEMP\finto"; $app = "$env:RUNNER_TEMP\app"
New-Item -ItemType Directory -Force "$s\rel\latest\download", "$s\rel\download\v$versione", $app | Out-Null
$ssl = 'C:\Program Files\Git\usr\bin\openssl.exe'
Push-Location $s
$ErrorActionPreference = 'Continue'
& $ssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.crt -days 2 -subj "/CN=prova" 2>$null
& $ssl req -newkey rsa:2048 -nodes -keyout s.key -out s.csr -subj "/CN=localhost" 2>$null
"subjectAltName=DNS:localhost" | Out-File ext -Encoding ascii
& $ssl x509 -req -in s.csr -CA ca.crt -CAkey ca.key -CAcreateserial -out s.crt -days 2 -extfile ext 2>$null
certutil -addstore -f Root ca.crt | Out-Null
$ErrorActionPreference = 'Stop'
@'
import http.server, ssl
h = http.server.ThreadingHTTPServer(('127.0.0.1', 443), http.server.SimpleHTTPRequestHandler)
c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); c.load_cert_chain('s.crt', 's.key')
h.socket = c.wrap_socket(h.socket, server_side=True); h.serve_forever()
'@ | Out-File srv.py -Encoding ascii
$srv = Start-Process python srv.py -PassThru -WindowStyle Hidden
Pop-Location
Start-Sleep 3

function Pubblica($exe) {
    Copy-Item $exe "$s\rel\download\v$versione\Multi-Tool.exe" -Force
    $h = (Get-FileHash $exe).Hash.ToLower()
    [IO.File]::WriteAllText("$s\rel\latest\download\versione.txt", "$versione`n$h`n$((Get-Item $exe).Length)`nProva`n")
}
function Prova($attesa, $cosa) {
    Copy-Item $vecchia "$app\Multi-Tool.exe" -Force
    $env:MT_AGGIORNA = '1'
    Start-Process "$app\Multi-Tool.exe"
    Start-Sleep 25
    $p = @(Get-Process Multi-Tool -ErrorAction SilentlyContinue)
    $h = (Get-FileHash "$app\Multi-Tool.exe").Hash
    $resti = @(Get-ChildItem $app).Name -join ', '
    Write-Host "$cosa`: processi $($p.Count), file: $resti"
    if ($p.Count -ne 1) { throw "$cosa`: mi aspettavo un solo programma aperto" }
    if ($h -ne (Get-FileHash $attesa).Hash) { throw "$cosa`: al suo posto c'è il file sbagliato" }
    if ($resti -ne 'Multi-Tool.exe') { throw "$cosa`: sono rimasti dei resti" }
    $p | Stop-Process
    Start-Sleep 2
}
Pubblica $nuova
Prova $nuova 'Aggiornamento buono'
# Una versione che non parte: deve tornare quella di prima
Pubblica 'C:\Windows\System32\where.exe'
Prova $vecchia 'Versione che non parte'
Stop-Process $srv
