# Read-only helper shared by the disposable installer harness and its regression
# check. Missing keys/values are normal for a fresh Windows profile. Other errors
# (such as access denied) must still surface rather than masquerade as absence.
function Get-InstallerRegistryValue([string]$Key, [string]$Name) {
    [Microsoft.Win32.Registry]::GetValue($Key, $Name, $null)
}
