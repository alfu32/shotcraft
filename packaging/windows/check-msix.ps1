param(
  [Parameter(Mandatory=$true)][ValidateSet('x64','arm64')][string]$Arch,
  [Parameter(Mandatory=$true)][string]$Version
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Identity = Get-Content (Join-Path $PSScriptRoot 'store-identity.json') -Raw | ConvertFrom-Json
$Assets = Join-Path $Root 'target\release-assets'
$Public = Join-Path $Assets "shotcraft-$Version-windows-$Arch.cer"
$Msix = Join-Path $Assets "shotcraft-$Version-windows-$Arch.msix"
$Certificate = [Security.Cryptography.X509Certificates.X509Certificate2]::new($Public)
$Store = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPeople','LocalMachine')
$Installed = $null
$AddedCertificate = $false
try {
  if ($Certificate.Subject -cne $Identity.publisher) { throw 'Public certificate publisher mismatch' }
  $Store.Open([Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite)
  if ($Store.Certificates.Find([Security.Cryptography.X509Certificates.X509FindType]::FindByThumbprint,$Certificate.Thumbprint,$false).Count -eq 0) {
    $Store.Add($Certificate)
    $AddedCertificate = $true
  }
  if (Get-AppxPackage -Name $Identity.name) { throw 'Unexpected pre-existing Store package on CI runner' }
  Add-AppxPackage -Path $Msix -ErrorAction Stop
  $Installed = Get-AppxPackage -Name $Identity.name
  $Metadata = Get-Content "$Msix.manifest.json" -Raw | ConvertFrom-Json
  if (-not $Installed -or $Installed.PackageFamilyName -cne $Identity.packageFamilyName -or
      $Installed.Publisher -cne $Identity.publisher -or $Installed.Version.ToString() -ne $Metadata.packageVersion -or
      $Installed.Architecture.ToString() -ine $Arch) { throw 'Installed MSIX identity/version/architecture mismatch' }
  $Executable = Join-Path $Installed.InstallLocation 'shotcraft.exe'
  python -c "import subprocess,sys; actual=subprocess.check_output([sys.argv[1],'--version'],text=True).strip(); assert actual=='Shotcraft '+sys.argv[2],actual; print(actual)" $Executable $Version
  if ($LASTEXITCODE -ne 0) { throw 'Installed MSIX command launch failed' }

  # Started the way people start it, Shotcraft must show only its own window, never a console.
  $Alias = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\shotcraft.exe'
  $Launches = [ordered]@{
    'start-menu' = { Start-Process "shell:AppsFolder\$($Installed.PackageFamilyName)!Shotcraft" }
    'alias' = { Start-Process -FilePath $Alias }
  }
  $Failures = @()
  foreach ($How in $Launches.Keys) {
    Get-Process shotcraft -ErrorAction SilentlyContinue | Stop-Process -Force
    if ($How -eq 'alias' -and -not (Test-Path $Alias)) { $Failures += 'the shotcraft.exe command alias was not installed'; continue }
    & $Launches[$How]
    $Process = $null
    for ($Try = 0; $Try -lt 80 -and -not $Process; $Try++) {
      Start-Sleep -Milliseconds 250
      $Process = Get-Process shotcraft -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    if (-not $Process) { $Failures += "Shotcraft did not start from the $How"; continue }
    Start-Sleep -Seconds 4
    $Report = Join-Path $Assets "console-check-$Arch-$How.json"
    python (Join-Path $PSScriptRoot 'console_check.py') $Process.Id $Report
    $Outcome = $LASTEXITCODE
    $Children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($Process.Id)" | ForEach-Object { $_.Name })
    Write-Host "Launched from the ${How}: $(Get-Content $Report -Raw) children=[$($Children -join ', ')]"
    Get-Process shotcraft -ErrorAction SilentlyContinue | Stop-Process -Force
    Remove-Item $Report -Force
    if ($Outcome -eq 2) { $Failures += "Shotcraft stopped by itself after starting from the $How" }
    elseif ($Outcome -ne 0) { $Failures += "Shotcraft opened a console when started from the $How" }
    if ($Children | Where-Object { $_ -match '^(conhost|OpenConsole|WindowsTerminal)\.exe$' }) {
      $Failures += "Shotcraft started a terminal process when started from the $How"
    }
  }
  if ($Failures) { throw ($Failures -join '; ') }
} finally {
  Get-Process shotcraft -ErrorAction SilentlyContinue | Stop-Process -Force
  try {
    if ($Installed) { Remove-AppxPackage -Package $Installed.PackageFullName -ErrorAction Stop }
  } finally {
    if ($AddedCertificate) { $Store.Remove($Certificate) }
    $Store.Close()
    $Certificate.Dispose()
  }
}
