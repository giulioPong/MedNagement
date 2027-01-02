<#
.SYNOPSIS
  Build di release firmata di MedNagement: installer NSIS, firma per l'updater e latest.json.

.DESCRIPTION
  1. Controlla che la versione coincida in tauri.conf.json, Cargo.toml e package.json, che non ci
     siano modifiche non committate, che il commit sia quello di origin/main e che il tag vX.Y.Z
     non esista già: l'installer firmato deve corrispondere a un commit preciso di main.
     Su quel commit i controlli automatici (workflow "Controlli") devono essere finiti e verdi:
     serve `gh` collegato a GitHub.
  2. Controlla le dipendenze Rust con `cargo audit` (vulnerabilità note in Cargo.lock): se ce
     n'è una la release si ferma. Serve `cargo install cargo-audit --locked`.
  3. Rigenera THIRD-PARTY-NOTICES.txt (incluso nell'installer): se cambia, la release si ferma
     finché non lo si committa.
  4. Chiede la password della chiave privata (non viene salvata: vale solo per questo processo).
  5. Esegue `npm run tauri build`, che firma l'installer con la chiave privata.
  6. Scrive latest.json accanto all'installer, con la firma e l'indirizzo su GitHub Releases.
  7. Raccoglie le source map del frontend (sourcemaps/, fuori dall'installer) in uno ZIP accanto
     all'installer: servono a decodificare gli stack degli errori nei log esportati.
  8. Solo con -Publish: crea la release vX.Y.Z su GitHub con installer, latest.json e source map.

  Le note di rilascio finiscono in latest.json (pubblico): niente nomi di persone o dello studio.

.EXAMPLE
  .\scripts\release.ps1 -Notes "Prima versione"
.EXAMPLE
  .\scripts\release.ps1 -Notes "- Anteprima TIFF più veloce" -Publish
#>
param(
  [Parameter(Mandatory = $true)][string]$Notes,
  [string]$KeyPath = (Join-Path $env:USERPROFILE ".tauri\mednagement.key"),
  [string]$Repo = "giulioPong/MedNagement",
  [switch]$Publish
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# ── versione, uguale ovunque ──
$conf = Get-Content "src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json
$version = $conf.version
$pkg = (Get-Content "package.json" -Raw | ConvertFrom-Json).version
$cargo = (Select-String -Path "src-tauri\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($pkg -ne $version -or $cargo -ne $version) {
  throw "Versioni diverse: tauri.conf.json $version, package.json $pkg, Cargo.toml $cargo. Allineale prima della release."
}
if (-not $conf.plugins.updater.pubkey) { throw "Manca la chiave pubblica in plugins.updater.pubkey." }
if (-not (Test-Path $KeyPath)) { throw "Chiave privata non trovata: $KeyPath" }

# ── l'installer firmato corrisponde a un commit preciso di main, mai pubblicato prima ──
if (git status --porcelain) {
  throw "Ci sono modifiche non committate: committale (o annullale) prima della release."
}
git fetch --quiet --tags origin
if ($LASTEXITCODE -ne 0) { throw "Non riesco a leggere origin: serve la connessione a GitHub per controllare main e i tag." }
$head = git rev-parse HEAD
$main = git rev-parse origin/main
if ($head -ne $main) {
  throw "Il commit attuale ($($head.Substring(0, 7))) non è origin/main ($($main.Substring(0, 7))): la release si fa da main aggiornato."
}
git rev-parse --quiet --verify "refs/tags/v$version" | Out-Null
if ($LASTEXITCODE -eq 0) {
  throw "Il tag v$version esiste già: aumenta la versione prima di una nuova release."
}

# ── i controlli automatici (test Rust su Windows, interfaccia, end-to-end) sono verdi su questo commit ──
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
  throw "gh non trovato: serve per leggere l'esito dei controlli su GitHub (https://cli.github.com)."
}
$json = gh run list --repo $Repo --workflow controlli.yml --commit $head --limit 20 --json "status,conclusion,event,headBranch,url"
if ($LASTEXITCODE -ne 0) { throw "Non riesco a leggere l'esito dei controlli su GitHub: prova 'gh auth status'." }
# solo le esecuzioni su main; la prima è la più recente, e un nuovo tentativo ne aggiorna l'esito
$runs = ($json | Out-String | ConvertFrom-Json) | Where-Object { $_.headBranch -eq "main" }
$run = $runs | Select-Object -First 1
if (-not $run) { throw "Nessun controllo automatico per il commit $($head.Substring(0, 7)) su main: avvialo da Actions -> Controlli -> Run workflow." }
if ($run.status -ne "completed") { throw "I controlli automatici sono ancora in corso: aspetta che finiscano. $($run.url)" }
if ($run.conclusion -ne "success") { throw "I controlli automatici non sono verdi ($($run.conclusion)): la release si ferma. $($run.url)" }

Write-Host "Release MedNagement $version" -ForegroundColor Cyan

# ── vulnerabilità note nelle dipendenze Rust (SQLCipher, Tauri, crittografia...) ──
# Obbligatorio: senza cargo-audit la release non parte. Un avviso da accettare consapevolmente
# va in src-tauri\.cargo\audit.toml ([advisories] ignore = ["RUSTSEC-..."]) con il motivo.
if (-not (Get-Command cargo-audit -ErrorAction SilentlyContinue)) {
  throw "cargo-audit non trovato: installalo con 'cargo install cargo-audit --locked'."
}
Push-Location "src-tauri"
try {
  cargo audit
  if ($LASTEXITCODE -ne 0) { throw "cargo audit ha trovato vulnerabilità note nelle dipendenze: aggiornale (cargo update) prima della release." }
} finally {
  Pop-Location
}

# avvisi di terze parti aggiornati alle dipendenze di questa build (finiscono nell'installer)
node scripts/third-party-notices.mjs
if ($LASTEXITCODE -ne 0) { throw "Generazione degli avvisi di terze parti non riuscita." }
# solo il contenuto: il generatore scrive a capo LF e Git li riporta a CRLF, non è un cambiamento
git diff --quiet --ignore-cr-at-eol -- THIRD-PARTY-NOTICES.txt
if ($LASTEXITCODE -ne 0) {
  throw "THIRD-PARTY-NOTICES.txt è cambiato con le dipendenze: committalo su main e rilancia la release."
}

# ── chiave privata e password solo in questo processo ──
$secure = Read-Host "Password della chiave di firma" -AsSecureString
$bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
try {
  $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $KeyPath -Raw
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
  npm run tauri build
  if ($LASTEXITCODE -ne 0) { throw "Build non riuscita (codice $LASTEXITCODE)." }
} finally {
  [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
  Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}

# ── installer, firma, latest.json ──
$nsis = "src-tauri\target\release\bundle\nsis"
$exe = Get-ChildItem $nsis -Filter "*_${version}_x64-setup.exe" | Select-Object -First 1
if (-not $exe) { throw "Installer della versione $version non trovato in $nsis." }
$sigPath = "$($exe.FullName).sig"
if (-not (Test-Path $sigPath)) { throw "Firma non trovata: $sigPath" }
$assetName = $exe.Name -replace ' ', '.'  # GitHub sostituisce gli spazi nei nomi degli allegati
$latest = [ordered]@{
  version   = $version
  notes     = $Notes
  pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
  platforms = [ordered]@{
    "windows-x86_64" = [ordered]@{
      signature = (Get-Content $sigPath -Raw).Trim()
      url       = "https://github.com/$Repo/releases/download/v$version/$assetName"
    }
  }
}
$latestPath = Join-Path $nsis "latest.json"
# UTF-8 SENZA BOM: il lettore JSON dell'updater rifiuta il BOM che PowerShell 5.1 aggiungerebbe
[IO.File]::WriteAllText((Join-Path $root $latestPath), ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))
$hash = (Get-FileHash $exe.FullName -Algorithm SHA256).Hash.ToLower()

Write-Host ""
Write-Host "Installer: $($exe.FullName)" -ForegroundColor Green
Write-Host "  $([math]::Round($exe.Length / 1MB, 1)) MB, SHA-256 $hash"
Write-Host "Firma:     $sigPath"
Write-Host "latest.json: $latestPath"

# ── source map del frontend (mai nell'installer: Vite le sposta fuori da dist/) ──
$mapsZip = Join-Path $nsis "MedNagement_${version}_sourcemaps.zip"
if (-not (Get-ChildItem "sourcemaps\*.map" -ErrorAction SilentlyContinue)) { throw "Source map non trovate in sourcemaps\: la build del frontend non le ha scritte." }
Compress-Archive -Path "sourcemaps\*.map" -DestinationPath $mapsZip -Force
Write-Host "Source map: $mapsZip"

if (-not $Publish) {
  Write-Host ""
  Write-Host "Per pubblicare (le copie installate la vedranno come aggiornamento):"
  Write-Host "  gh release create v$version `"$($exe.FullName)`" `"$latestPath`" `"$mapsZip`" --repo $Repo --title `"MedNagement $version`" --notes `"$Notes`""
  exit 0
}

$answer = Read-Host "Pubblicare la release v$version su github.com/$Repo? Le copie installate la scaricheranno. (s/N)"
if ($answer -notmatch '^[sS]') { Write-Host "Non pubblicata."; exit 0 }
gh release create "v$version" $exe.FullName $latestPath $mapsZip --repo $Repo --title "MedNagement $version" --notes $Notes
if ($LASTEXITCODE -ne 0) { throw "Pubblicazione non riuscita." }
Write-Host "Pubblicata: https://github.com/$Repo/releases/tag/v$version" -ForegroundColor Green

# Il sito punta all'installer dell'ultima release: ripubblicarlo ora (su main, vedi sito.yml)
gh workflow run sito.yml --repo $Repo --ref main
if ($LASTEXITCODE -eq 0) { Write-Host "Sito in ripubblicazione con il nuovo installer." } else { Write-Warning "Sito non ripubblicato: avvialo da Actions -> Sito -> Run workflow." }
