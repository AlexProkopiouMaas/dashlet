$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'installer-registry.ps1')

# Read only: no installer, registry writes, startup changes or app launch. In
# particular, exercise a missing VALUE in an existing key, which PowerShell's
# Get-ItemPropertyValue can throw for even with -ErrorAction SilentlyContinue.
$missingName = 'DashletTestAbsent-' + [guid]::NewGuid().ToString('N')
$existingKey = 'HKEY_CURRENT_USER\Software'
if (-not (Test-Path -LiteralPath 'HKCU:\Software')) { throw 'Expected existing test key missing' }
if ($null -ne (Get-InstallerRegistryValue $existingKey $missingName)) { throw 'Missing value must return null' }
if ($null -ne (Get-InstallerRegistryValue "$existingKey\$missingName" 'Absent')) { throw 'Missing key must return null' }
$product = Get-InstallerRegistryValue 'HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion' 'ProductName'
if ([string]::IsNullOrWhiteSpace($product) -or $product -notlike '*Windows*') { throw 'Existing registry value was not read' }
'Installer registry regression checks passed (existing value, absent value, absent key); no writes performed.'
