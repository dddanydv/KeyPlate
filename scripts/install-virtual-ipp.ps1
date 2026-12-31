param(
  [Parameter(Mandatory = $true)]
  [string]$Url,
  [string]$Name = "Keyplate Studio Hold"
)

$ErrorActionPreference = "Stop"
$cleanUrl = $Url.Trim().TrimEnd("/")
if ($cleanUrl -match '^ipp://') { $cleanUrl = $cleanUrl -replace '^ipp://', 'http://' }
elseif ($cleanUrl -match '^ipps://') { $cleanUrl = $cleanUrl -replace '^ipps://', 'https://' }
elseif ($cleanUrl -notmatch '^https?://') { $cleanUrl = "http://$cleanUrl" }
if ($cleanUrl -notmatch '/ipp(/print|/printer)?$') { $cleanUrl = "$cleanUrl/ipp/print" }

Write-Host "Installazione Stampante Virtuale Keyplate '$Name' -> $cleanUrl" -ForegroundColor Cyan

$existing = Get-Printer -Name $Name -ErrorAction SilentlyContinue
if ($existing) {
  Remove-Printer -Name $Name -ErrorAction SilentlyContinue
}

try {
  if (-not (Get-PrinterDriver -Name "Microsoft IPP Class Driver" -ErrorAction SilentlyContinue)) {
    Add-PrinterDriver -Name "Microsoft IPP Class Driver" -ErrorAction SilentlyContinue | Out-Null
  }
  Add-Printer -Name $Name -PortName $cleanUrl -DriverName "Microsoft IPP Class Driver" | Out-Null
  Write-Host "OK: '$Name' pronta! Stampa da qualsiasi app verso questa stampante per inviare il file in Hold Queue." -ForegroundColor Green
} catch {
  Write-Host "Tentativo fallback con Add-Printer -IppURL (Windows 11 WPP)..." -ForegroundColor Yellow
  Add-Printer -IppURL $cleanUrl | Out-Null
  Write-Host "OK: stampante IPP registrata ($cleanUrl)." -ForegroundColor Green
}