param(
  [Parameter(Mandatory = $true)]
  [ValidatePattern('^\d+\.\d+\.\d+$')]
  [string]$Version
)

$ErrorActionPreference = "Stop"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$root = Split-Path -Parent $PSScriptRoot

function Patch-Regex([string]$Rel, [string]$Pattern, [string]$Replacement) {
  $full = Join-Path $root $Rel
  $txt = [System.IO.File]::ReadAllText($full, $utf8NoBom) -replace "`r?`n", "`n"
  $next = [regex]::Replace($txt, $Pattern, $Replacement, 1)
  if ($next -eq $txt) {
    Write-Host "INVARIATO: $Rel (gia a $Version?)" -ForegroundColor Yellow
  } else {
    [System.IO.File]::WriteAllText($full, $next, $utf8NoBom)
    Write-Host "OK: $Rel -> $Version" -ForegroundColor Green
  }
}

Patch-Regex "Cargo.toml" '(?m)^version\s*=\s*"\d+\.\d+\.\d+"' "version = `"$Version`""
Patch-Regex "apps\keyplate-ui\package.json" '(?m)^(\s*"version"\s*:\s*)"\d+\.\d+\.\d+"' "`$1`"$Version`""
Patch-Regex "apps\keyplate-ui\src-tauri\tauri.conf.json" '(?m)^(\s*"version"\s*:\s*)"\d+\.\d+\.\d+"' "`$1`"$Version`""