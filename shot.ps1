param([string]$name="shot",[string]$envstr="",[int]$timeout=120)
$ErrorActionPreference="Stop"
$proj="C:\Users\khong\Documents\Qwen\voxelgame"
$out=Join-Path $env:TEMP ("opencode\" + $name + ".bmp")
$png=Join-Path $env:TEMP ("opencode\" + $name + ".png")
Remove-Item $out -ErrorAction SilentlyContinue
Remove-Item $png -ErrorAction SilentlyContinue
Remove-Item Env:VOXEL_CMD,Env:VOXEL_LOOK,Env:VOXEL_CAM,Env:VOXEL_CHAT,Env:VOXEL_WORLDMAP,Env:VOXEL_MAPCLICK,Env:VOXEL_RENDER -ErrorAction SilentlyContinue
$env:VOXEL_W="1280"; $env:VOXEL_H="720"; $env:VOXEL_HUD="0"
$env:VOXEL_SCREENSHOT=$out
if ($envstr -ne "") {
  foreach ($kv in $envstr.Split(";")) {
    if ($kv -match "^(.*?)=(.*)$") { [Environment]::SetEnvironmentVariable($Matches[1],$Matches[2],"Process") }
  }
}
$p = Start-Process -FilePath "$proj\target\release\voxelgame.exe" -WorkingDirectory $proj -PassThru
$deadline=(Get-Date).AddSeconds($timeout)
while (-not (Test-Path $out) -and -not $p.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 300 }
Start-Sleep -Milliseconds 500
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
if (Test-Path $out) {
  Add-Type -AssemblyName System.Drawing
  $bmp=[System.Drawing.Image]::FromFile($out)
  $bmp.Save($png,[System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Output "saved $png"
} else { Write-Output "NO SCREENSHOT (exited=$($p.HasExited))" }