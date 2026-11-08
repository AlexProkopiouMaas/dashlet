param([Parameter(Mandatory=$true)][string]$Loader)

# Read-only runtime discovery through the same Microsoft loader API apps use.
# Supply the x64 WebView2Loader.dll from the app's locked webview2-com-sys SDK.
$ErrorActionPreference = 'Stop'
$loaderPath = (Resolve-Path -LiteralPath $Loader).Path
if (-not [Environment]::Is64BitProcess) { throw 'Use a 64-bit PowerShell process' }
$literalPath = $loaderPath.Replace('"', '""')
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class DashletWebViewRuntimeProbe {
    [DllImport(@"$literalPath", CallingConvention=CallingConvention.StdCall, CharSet=CharSet.Unicode)]
    public static extern int GetAvailableCoreWebView2BrowserVersionString(string folder, out IntPtr version);
}
"@
$versionPointer = [IntPtr]::Zero
$result = [DashletWebViewRuntimeProbe]::GetAvailableCoreWebView2BrowserVersionString($null, [ref]$versionPointer)
try {
    $version = if ($versionPointer -ne [IntPtr]::Zero) { [Runtime.InteropServices.Marshal]::PtrToStringUni($versionPointer) } else { $null }
    [pscustomobject]@{
        observedUtc = [DateTime]::UtcNow.ToString('o')
        api = 'GetAvailableCoreWebView2BrowserVersionString'
        hresult = $result
        version = $version
        available = ($result -eq 0 -and -not [string]::IsNullOrEmpty($version))
        loaderSha256 = (Get-FileHash -LiteralPath $loaderPath -Algorithm SHA256).Hash
    } | ConvertTo-Json
} finally {
    if ($versionPointer -ne [IntPtr]::Zero) { [Runtime.InteropServices.Marshal]::FreeCoTaskMem($versionPointer) }
}
