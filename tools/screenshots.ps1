<#
.SYNOPSIS
  Takes one PNG per widget from the gallery's "Shots" page, for the documentation.

.DESCRIPTION
  Builds and starts the gallery with GUI_SHOTS=<json>, waits until the page has written the
  rectangle of every widget cell (and they stopped changing), then crops each cell from the
  screen into docs/book/src/img/widgets/<theme>/<name>.png. Run it on Windows, on a quiet
  desktop: the gallery window must be visible and not covered. Don't touch the mouse meanwhile
  (a hovered widget would be captured hovered).

  powershell -ExecutionPolicy Bypass -File tools\screenshots.ps1 [-Themes dark,light]
#>
param(
  [string[]]$Themes = @('dark', 'light'),
  [string]$Out = (Join-Path $PSScriptRoot '..\docs\book\src\img\widgets')
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W32 {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
[void][W32]::SetProcessDPIAware()

Push-Location $root
try {
  cargo build --release -p gallery
  if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
  $exe = Join-Path $root 'target\release\gallery.exe'

  foreach ($theme in $Themes) {
    $json = Join-Path $env:TEMP "gui-shots-$theme.json"
    Remove-Item $json -ErrorAction SilentlyContinue
    $env:GUI_SHOTS = $json
    $env:GUI_THEME = $theme
    $p = Start-Process $exe -PassThru
    try {
      # wait for the file, then until it stays the same for a second (animations settled)
      $deadline = (Get-Date).AddSeconds(40)
      while (-not (Test-Path $json)) {
        if ((Get-Date) -gt $deadline) { throw "gallery never wrote $json" }
        Start-Sleep -Milliseconds 200
      }
      $last = ''
      $same = 0
      while ($same -lt 5) {
        Start-Sleep -Milliseconds 250
        $now = Get-Content $json -Raw
        if ($now -eq $last) { $same++ } else { $same = 0; $last = $now }
      }
      $p.Refresh()
      $h = $p.MainWindowHandle
      [void][W32]::SetForegroundWindow($h)
      Start-Sleep -Milliseconds 600
      $scale = [W32]::GetDpiForWindow($h) / 96.0
      $pt = New-Object W32+POINT
      [void][W32]::ClientToScreen($h, [ref]$pt)

      $dir = Join-Path $Out $theme
      New-Item -ItemType Directory -Force $dir | Out-Null
      $rects = $last | ConvertFrom-Json
      foreach ($prop in $rects.PSObject.Properties) {
        $r = $prop.Value
        $x = [int][Math]::Round($pt.X + $r[0] * $scale)
        $y = [int][Math]::Round($pt.Y + $r[1] * $scale)
        $w = [int][Math]::Round($r[2] * $scale)
        $hh = [int][Math]::Round($r[3] * $scale)
        $bmp = New-Object System.Drawing.Bitmap $w, $hh
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
        $bmp.Save((Join-Path $dir "$($prop.Name).png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
      }
      Write-Host "${theme}: $(@($rects.PSObject.Properties).Count) images in $dir"
    }
    finally {
      if (-not $p.HasExited) { $p.Kill() }
    }
  }
}
finally {
  Remove-Item Env:GUI_SHOTS, Env:GUI_THEME -ErrorAction SilentlyContinue
  Pop-Location
}
