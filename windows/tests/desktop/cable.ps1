# Installs a virtual sound cable (VB-CABLE, by VB-Audio) on a throwaway Windows machine that has no sound device.
# Not for a person's computer: it trusts the driver's signer without asking.
$ErrorActionPreference = "Stop"
$dir = "$env:TEMP\cable"
Invoke-WebRequest https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack43.zip -OutFile "$dir.zip"
Expand-Archive "$dir.zip" $dir -Force
$store = New-Object System.Security.Cryptography.X509Certificates.X509Store "TrustedPublisher", "LocalMachine"
$store.Open("ReadWrite")
Get-ChildItem $dir -Include *.cat, *.sys -Recurse | ForEach-Object {
  $signer = (Get-AuthenticodeSignature $_.FullName).SignerCertificate
  if ($signer) { "$($_.Name): $($signer.Subject)"; $store.Add($signer) }
}
$store.Close()
$setup = Start-Process "$dir\VBCABLE_Setup_x64.exe" -ArgumentList "-i", "-h" -PassThru
if (-not $setup.WaitForExit(90000)) { $setup.Kill(); "the installer did not finish" }
Restart-Service AudioEndpointBuilder -Force; Start-Service AudioSrv
Start-Sleep 5
$found = (Get-PnpDevice -Class AudioEndpoint -Status OK -ErrorAction SilentlyContinue).FriendlyName -join ", "
"::notice title=sound::$found"
