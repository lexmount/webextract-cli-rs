param([Parameter(Mandatory = $true)][string]$Binary)
$ErrorActionPreference = "Stop"

# Stub downloads in this process so the first release can be tested before publication.
function Invoke-WebRequest {
  param([switch]$UseBasicParsing, [string]$Uri, [string]$OutFile)
  if (-not $Uri.StartsWith($fixtureUrl)) { throw "Unexpected release URL $Uri" }
  Copy-Item (Join-Path $fixtureDir $Uri.Substring($fixtureUrl.Length)) $OutFile
}

$fixtureVersion = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$fixtureUrl = "https://cli-bin-1377899528.cos.ap-nanjing.myqcloud.com/releases/webextract-cli/v$fixtureVersion/"
$fixtureDir = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
$fixtureAsset = "webextract-cli-v$fixtureVersion-x86_64-pc-windows-msvc.exe"
$skill = Join-Path $fixtureDir "Installed Skill"
New-Item -ItemType Directory -Path $fixtureDir | Out-Null
try {
  Copy-Item -Recurse "skills\lexmount-webextract" $skill
  Copy-Item $Binary (Join-Path $fixtureDir $fixtureAsset)
  $hash = (Get-FileHash $Binary -Algorithm SHA256).Hash
  "$hash  $fixtureAsset" | Set-Content -Encoding ASCII (Join-Path $fixtureDir "SHA256SUMS")
  $env:LEXMOUNT_API_KEY = "local-fixture"
  $env:LEXMOUNT_PROJECT_ID = "local-project"
  $env:LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE = Join-Path $fixtureDir "unused.json"
  & (Join-Path $skill "scripts\bootstrap.ps1")
  $report = & (Join-Path $skill "scripts\doctor.ps1") | Out-String | ConvertFrom-Json
  if (-not $report.ok) { throw "Skill doctor failed" }

  "corrupt" | Set-Content (Join-Path $fixtureDir $fixtureAsset)
  try {
    & (Join-Path $skill "scripts\bootstrap.ps1")
    throw "Bootstrap accepted an invalid checksum"
  } catch {
    if ($_.Exception.Message -notmatch "SHA-256 mismatch") { throw }
  }
  if ((Get-FileHash (Join-Path $skill "bin\webextract-cli.exe")).Hash -ne $hash) {
    throw "Verified executable was replaced"
  }
} finally {
  Remove-Item -Recurse -Force $fixtureDir
}
