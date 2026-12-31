# Opened by publish.bat. The first time it also makes the project page and the secret key.
# With -Page (update-page.bat) only README.md and its pictures are sent: no new version, nothing is built.
# With -Android (publish-android.bat) GitHub builds the Android app from the branch "android"; "main" stays as it is,
# except for the text and the pictures of the project page.
param([switch]$Page, [switch]$Android)
$ErrorActionPreference = 'Continue'   # the programs below write ordinary messages to the error stream
$name = 'interust'
Set-Location -LiteralPath $PSScriptRoot

function Stop-Here($why) { Write-Host ''; Write-Host $why -ForegroundColor Yellow; exit 1 }
function Ask($what) { (Read-Host "$what (Y/N)") -match '^\s*y' }
function Refresh-Path {
  $env:Path = $env:Path + ';' + [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
}

$v = [regex]::Match([IO.File]::ReadAllText("$PSScriptRoot/Cargo.toml"), '(?m)^version = "([0-9.]+)"').Groups[1].Value
if (-not $v) { Stop-Here 'Cargo.toml has no version number.' }
if ($Android) {
  $v = [regex]::Match([IO.File]::ReadAllText("$PSScriptRoot/android/Cargo.toml"), '(?m)^version = "([0-9.]+)"').Groups[1].Value
  if (-not $v) { Stop-Here 'android/Cargo.toml has no version number.' }
  if (([IO.File]::ReadAllLines("$PSScriptRoot/android/WHATSNEW.txt"))[0].Trim() -ne $v) { Stop-Here "android/WHATSNEW.txt must begin with $v and say what is new." }
}
if (-not $Page -and -not $Android -and ([IO.File]::ReadAllLines("$PSScriptRoot/WHATSNEW.txt"))[0].Trim() -ne $v) { Stop-Here "WHATSNEW.txt must begin with $v and say what is new." }

# ---- the two programs this needs
foreach ($p in @(@('git', 'Git.Git', 'Git'), @('gh', 'GitHub.cli', 'GitHub CLI'))) {
  if (Get-Command $p[0] -ErrorAction SilentlyContinue) { continue }
  Write-Host "This needs $($p[2]), a free program."
  if (-not (Ask 'Install it now?')) { Stop-Here "Without $($p[2]) this cannot go on." }
  winget install --id $p[1] -e
  Refresh-Path
  if (-not (Get-Command $p[0] -ErrorAction SilentlyContinue)) { Stop-Here "$($p[2]) is installed. Close this window and open publish.bat again." }
}

# ---- signing in, on GitHub's own page
$who = (gh auth status --hostname github.com 2>&1 | Out-String)
if ($LASTEXITCODE -ne 0) {
  Write-Host 'Sign in to GitHub. A code appears here: copy it, press Enter, and type it on the page that opens.'
  gh auth login --hostname github.com --git-protocol https --web --scopes workflow
  if ($LASTEXITCODE -ne 0) { Stop-Here 'You are not signed in to GitHub.' }
} elseif ($who -notmatch "'workflow'") {
  Write-Host 'GitHub has to allow this program to change the building instructions. Follow the steps below.'
  gh auth refresh --hostname github.com --scopes workflow
  if ($LASTEXITCODE -ne 0) { Stop-Here 'GitHub did not give the permission.' }
}
$login = (gh api user --jq .login | Out-String).Trim()
$id = (gh api user --jq .id | Out-String).Trim()
if (-not $login -or -not $id) { Stop-Here 'GitHub could not be reached.' }
$repo = "$login/$name"

Write-Host ''
if ($Page) {
  Write-Host "The text and the pictures of https://github.com/$repo will be changed."
  Write-Host 'The program stays as it is. Nobody gets an update from this.'
} elseif ($Android) {
  Write-Host "GitHub will build the Android app $v from this folder, at https://github.com/$repo"
  Write-Host 'Everybody can see the code there and download the app. The text of the project page is renewed, too.'
  Write-Host 'The Windows version stays as it is.'
} else {
  Write-Host "Interust $v will be put on https://github.com/$repo"
  Write-Host 'Everybody can see the code there and download the setup.'
}
if (-not (Ask 'Go on?')) { Stop-Here 'Nothing was published.' }

# ---- the project page
$seen = (gh repo view $repo --json visibility --jq .visibility 2>&1 | Out-String).Trim()
if ($LASTEXITCODE -ne 0) {
  if ($seen -notmatch 'Could not resolve') { Stop-Here "GitHub could not be reached. $seen" }
  gh repo create $repo --public --description 'A web browser for Windows and Android that stays light on memory, written in Rust'
  if ($LASTEXITCODE -ne 0) { Stop-Here 'The project page could not be made.' }
} elseif ($seen -ne 'PUBLIC') { Stop-Here "https://github.com/$repo is private, so nobody could download updates. Make it public in its Settings first." }

if ($Android -and $seen -ne 'PUBLIC') { Stop-Here 'There is no project page yet. Open publish.bat first.' }
# ---- the text and the pictures of the project page
function Update-Page {
  if ($seen -ne 'PUBLIC') { Stop-Here 'There is no project page yet. Open publish.bat first.' }
  $work = Join-Path ([IO.Path]::GetTempPath()) ('interust-' + [Guid]::NewGuid().ToString('N'))
  $cred = @('-c', 'credential.helper=', '-c', 'credential.helper=!gh auth git-credential', '-c', 'core.autocrlf=false', '-c', 'core.longpaths=true')
  foreach ($x in 'README.md', '.github/images') { if (-not (Test-Path -LiteralPath "$PSScriptRoot/$x")) { Stop-Here "$x is missing. Unzip the whole project again." } }
  git @cred clone --quiet --depth 1 --branch main "https://github.com/$repo.git" $work
  if ($LASTEXITCODE -ne 0) { Stop-Here 'The project could not be fetched from GitHub.' }
  git -C $work rm -r --quiet --ignore-unmatch .github/images
  New-Item -ItemType Directory -Force "$work/.github" | Out-Null
  Copy-Item -LiteralPath "$PSScriptRoot/README.md" -Destination $work -Force
  Copy-Item -LiteralPath "$PSScriptRoot/.github/images" -Destination "$work/.github" -Recurse -Force
  git @cred -C $work add -A
  git -C $work diff --cached --quiet
  if ($LASTEXITCODE -ne 0) {
    git @cred -C $work -c "user.name=$login" -c "user.email=$id+$login@users.noreply.github.com" commit --quiet -m 'New project page'
    if ($LASTEXITCODE -ne 0) { Stop-Here 'The files could not be packed.' }
    git @cred -C $work push --quiet origin main
    if ($LASTEXITCODE -ne 0) { Stop-Here 'The files could not be sent to GitHub.' }
  } else { Write-Host 'The page was already like this.' }
  # the short text, the link and the words at the right of the page
  gh repo edit $repo --description 'A web browser for Windows and Android that stays light on memory, written in Rust' --homepage "https://github.com/$repo/releases/latest" --add-topic 'browser,web-browser,windows,android,rust,webview2,adblock,download-manager' | Out-Null
  if ($LASTEXITCODE -ne 0) { Write-Host 'The page is changed, but not the short text at its right.' -ForegroundColor Yellow }
}
if ($Page) {
  Update-Page
  Write-Host ''
  Write-Host 'The page is changed.' -ForegroundColor Green
  Write-Host "Look at it here: https://github.com/$repo"
  exit 0
}

$tags = @(gh release list --repo $repo --limit 200 --json tagName --jq '.[].tagName')
if ($LASTEXITCODE -ne 0) { Stop-Here 'GitHub could not be reached.' }
if (-not $Android -and $tags -contains "v$v") { Stop-Here "Version $v is already published. A new version needs a higher number in Cargo.toml and WHATSNEW.txt." }

# ---- the secret key: updates are signed with it, and every Interust refuses updates without that signature
$file = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Interust secret key.txt'
$secrets = @(gh secret list --repo $repo --json name --jq '.[].name')
if ($LASTEXITCODE -ne 0) { Stop-Here 'GitHub could not be reached.' }
if ($Android -and $secrets -notcontains 'INTERUST_KEY') { Stop-Here 'The secret key is not at GitHub yet. Publish the Windows version once with publish.bat first.' }
if ($secrets -notcontains 'INTERUST_KEY') {
  if (-not (Test-Path -LiteralPath $file)) {
    if ($tags.Count) { Stop-Here "The secret key is missing. Put the file 'Interust secret key.txt' back in your Documents folder and open publish.bat again. Without it, people who have Interust cannot get updates." }
    $b = New-Object byte[] 32
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create(); $rng.GetBytes($b); $rng.Dispose()
    $hex = -join ($b | ForEach-Object { $_.ToString('x2') })
    [IO.File]::WriteAllLines($file, @($hex, '', 'This is the secret key of Interust updates. Never send it to anyone and never put it online.', 'Keep a copy somewhere safe, such as a USB stick.'))
  }
  $hex = ([IO.File]::ReadAllLines($file))[0].Trim()
  if ($hex -notmatch '^[0-9a-f]{64}$') { Stop-Here "The first line of $file is not a key." }
  $hex | gh secret set INTERUST_KEY --repo $repo
  if ($LASTEXITCODE -ne 0) { Stop-Here 'The key could not be given to GitHub.' }
}

if ($Android) { Update-Page }

# ---- sending the files: only the ones named here ever leave this folder
$work = Join-Path ([IO.Path]::GetTempPath()) ('interust-' + [Guid]::NewGuid().ToString('N'))
$cred = @('-c', 'credential.helper=', '-c', 'credential.helper=!gh auth git-credential', '-c', 'core.autocrlf=false', '-c', 'core.longpaths=true')
git @cred clone --quiet --depth 1 "https://github.com/$repo.git" $work
if ($LASTEXITCODE -ne 0) { Stop-Here 'The project could not be fetched from GitHub.' }
$branch = if ($Android) { 'android' } else { 'main' }
$flow = if ($Android) { 'android.yml' } else { 'publish.yml' }
git -C $work checkout --quiet -B $branch
git -C $work rm -r --quiet --ignore-unmatch .
if (-not (Test-Path -LiteralPath $work)) { New-Item -ItemType Directory $work | Out-Null }
foreach ($x in 'Cargo.toml', 'Cargo.lock', 'build.rs', 'make-setup.bat', 'check-graphics.bat', 'check-graphics.ps1', 'publish.bat', 'publish.ps1', 'publish-android.bat', 'update-page.bat', 'README.md', 'HANDOFF.md', 'WHATSNEW.txt', 'LICENSE', '.gitignore', '.gitattributes', '.github', 'src', 'assets', 'vendor', 'installer', 'android') {
  if (-not (Test-Path -LiteralPath "$PSScriptRoot/$x")) { Stop-Here "$x is missing. Unzip the whole project again." }
  Copy-Item -LiteralPath "$PSScriptRoot/$x" -Destination $work -Recurse -Force
}
if ($Android) { [IO.File]::WriteAllText("$work/android/built.txt", (Get-Date).ToUniversalTime().ToString('u')) }   # each time is a new build
git @cred -C $work add -A
git -C $work diff --cached --quiet
if ($LASTEXITCODE -ne 0) {
  # GitHub's own hidden address, so that your e-mail address does not become public
  git @cred -C $work -c "user.name=$login" -c "user.email=$id+$login@users.noreply.github.com" commit --quiet -m "Interust $(if ($Android) { 'for Android ' })$v"
  if ($LASTEXITCODE -ne 0) { Stop-Here 'The files could not be packed.' }
  # (the branch "android" is made new from "main" each time, so it has to replace the old one)
  if ($Android) { git @cred -C $work push --quiet --force origin android } else { git @cred -C $work push --quiet origin main }
  if ($LASTEXITCODE -ne 0) { Stop-Here 'The files could not be sent to GitHub.' }
} else {
  gh workflow run publish.yml --repo $repo   # the same files again, after a build that failed
  if ($LASTEXITCODE -ne 0) { Stop-Here 'GitHub did not start the build.' }
}
$sha = (git -C $work rev-parse HEAD | Out-String).Trim()

# ---- waiting for the setup
Write-Host ''
Write-Host "Sent. GitHub now makes the $(if ($Android) { 'app, which takes about 5 to 10 minutes' } else { 'setup, which takes 10 to 20 minutes' }). You can close this window; it goes on without you."
Start-Sleep -Seconds 20
for ($i = 0; $i -lt 180; $i++) {
  $run = (gh run list --repo $repo --workflow $flow --commit $sha --limit 1 --json status,conclusion,url --jq '.[] | [.status, .conclusion, .url] | @tsv' | Out-String).Trim() -split "`t"
  if ($run[0] -eq 'completed') {
    if ($run[1] -eq 'success') {
      Write-Host ''
      if ($Android) {
        Write-Host "Interust for Android $v is ready." -ForegroundColor Green
        Write-Host 'Open this address on your phone to download it:'
        Write-Host "https://github.com/$repo/releases/download/android-test/Interust.apk"
        exit 0
      }
      Write-Host "Interust $v is published." -ForegroundColor Green
      Write-Host "The page to share: https://github.com/$repo"
      Write-Host "The setup: https://github.com/$repo/releases/latest/download/Interust-Setup.exe"
      if (Test-Path -LiteralPath $file) { Write-Host "Keep a copy of this file in a safe place, and never send it to anyone: $file" }
      exit 0
    }
    Stop-Here "GitHub could not make the $(if ($Android) { 'app' } else { 'setup' }). Send Claude a picture of this page: $($run[-1])"
  }
  Write-Host '.' -NoNewline
  Start-Sleep -Seconds 20
}
Stop-Here "It takes longer than usual. See https://github.com/$repo/actions"
