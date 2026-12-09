# Drives a measured Mellow window with posted messages (no focus change, no cursor move).
# input.ps1 -ProcessId <pid> -Action <action> [-X] [-Y] [-Count] [-Delta] [-IntervalMs] [-Text] [-Key] [-Path] [-Name] [-Log]
#   place -X <width> -Y <height>    size the window (physical pixels), top-left of the screen
#   shot -Path <png> [-Scale 0.5]   the window's own pixels (PrintWindow), never what covers it
#   rect                            client size and DPI
#   click | rclick | move -X -Y     client pixels
#   wheel -X -Y -Count -Delta -IntervalMs   Count notches of Delta (120 = one notch down is -120)
#   key -Key <virtual-key code>     press and release
#   type -Text <text>               WM_CHAR per character
#   minimize | restore | close      close hides Mellow in the notification area (ADR-0056)
#   activate | deactivate           posts WM_ACTIVATE: GPUI takes the window for the foreground one
#                                   or not (Melli plays or rests) while focus stays where it is
# Every action appends {"t":"inject","name":...,"unix_ms":...} to -Log (when given) the moment its
# first message is posted, for analyze.mjs's input-to-frame times.
param(
  [Parameter(Mandatory)][int]$ProcessId, [Parameter(Mandatory)][string]$Action,
  [int]$X, [int]$Y, [int]$Count = 1, [int]$Delta = -120, [int]$IntervalMs = 16, [string]$Text, [int]$Key,
  [string]$Path, [double]$Scale = 0.5, [string]$Name, [string]$Log
)
. (Join-Path $PSScriptRoot 'common.ps1')
Assert-PerfProcess $ProcessId
$h = Get-PerfWindow $ProcessId
if ($h -eq [IntPtr]::Zero -and $Action -ne 'mark') { throw "no window for process $ProcessId" }

# The entry is named -Name (or the action) plus $Suffix; "kind" tells marks and ends from inputs.
function Write-Inject([string]$What, [string]$Suffix = '') {
  if ($Log) {
    $kind = if ($Action -eq 'mark') { 'mark' } elseif ($Suffix) { 'end' } else { 'input' }
    $line = '{"t":"inject","kind":"' + $kind + '","name":"' + ($(if ($Name) { $Name } else { $What })) + $Suffix + '","unix_ms":' + [PerfNative]::UnixMs().ToString('F3', [Globalization.CultureInfo]::InvariantCulture) + '}'
    Add-Content -LiteralPath $Log -Value $line -Encoding ascii
  }
}
function Send-Posted([uint32]$Message, [IntPtr]$WParam, [IntPtr]$LParam) { [PerfNative]::PostMessage($h, $Message, $WParam, $LParam) | Out-Null }

switch ($Action) {
  'place' { [PerfNative]::ShowWindow($h, 9) | Out-Null; [PerfNative]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, $X, $Y, 0x0014) | Out-Null } # NOZORDER | NOACTIVATE
  'rect' { $r = New-Object PerfNative+RECT; [PerfNative]::GetClientRect($h, [ref]$r) | Out-Null; "client $($r.R)x$($r.B), dpi $([PerfNative]::GetDpiForWindow($h))" }
  'shot' {
    Add-Type -AssemblyName System.Drawing
    $r = New-Object PerfNative+RECT; [PerfNative]::GetClientRect($h, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap $r.R, $r.B
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc(); [PerfNative]::PrintWindow($h, $dc, 3) | Out-Null; $g.ReleaseHdc($dc) # PW_CLIENTONLY | PW_RENDERFULLCONTENT
    $small = New-Object System.Drawing.Bitmap $bmp, ([int]($r.R * $Scale)), ([int]($r.B * $Scale))
    $small.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png); "saved $Path ($($r.R)x$($r.B), scale $Scale)"
  }
  'move' { Write-Inject 'move'; Send-Posted 0x0200 ([IntPtr]0) (ConvertTo-LParam $X $Y) }
  'click' {
    $l = ConvertTo-LParam $X $Y
    Send-Posted 0x0200 ([IntPtr]0) $l; Start-Sleep -Milliseconds 30
    Write-Inject 'click'
    Send-Posted 0x0201 ([IntPtr]1) $l; Start-Sleep -Milliseconds 30; Send-Posted 0x0202 ([IntPtr]0) $l
  }
  'rclick' {
    $l = ConvertTo-LParam $X $Y
    Send-Posted 0x0200 ([IntPtr]0) $l; Start-Sleep -Milliseconds 30
    Write-Inject 'rclick'
    Send-Posted 0x0204 ([IntPtr]2) $l; Start-Sleep -Milliseconds 30; Send-Posted 0x0205 ([IntPtr]0) $l
  }
  'wheel' {
    # WM_MOUSEWHEEL carries screen coordinates.
    $pt = New-Object PerfNative+POINT; $pt.X = $X; $pt.Y = $Y; [PerfNative]::ClientToScreen($h, [ref]$pt) | Out-Null
    Send-Posted 0x0200 ([IntPtr]0) (ConvertTo-LParam $X $Y)
    $w = [IntPtr]([long]$Delta * 65536) # the signed delta in the high word
    $l = ConvertTo-LParam $pt.X $pt.Y
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Write-Inject 'wheel'
    for ($i = 0; $i -lt $Count; $i++) {
      Send-Posted 0x020A $w $l
      $due = ($i + 1) * $IntervalMs
      while ($clock.ElapsedMilliseconds -lt $due) { Start-Sleep -Milliseconds 1 }
    }
    Write-Inject 'wheel' '-end'
  }
  'key' {
    $scan = [PerfNative]::MapVirtualKey([uint32]$Key, 0)
    Write-Inject 'key'
    Send-Posted 0x0100 ([IntPtr]$Key) ([IntPtr](1 -bor ($scan -shl 16))); Start-Sleep -Milliseconds 30
    Send-Posted 0x0101 ([IntPtr]$Key) ([IntPtr](1 -bor ($scan -shl 16) -bor (3 -shl 30)))
  }
  'type' { Write-Inject 'type'; foreach ($c in $Text.ToCharArray()) { Send-Posted 0x0102 ([IntPtr][int]$c) ([IntPtr]1); Start-Sleep -Milliseconds 40 } }
  'activate' { Write-Inject 'activate'; Send-Posted 0x0006 ([IntPtr]1) ([IntPtr]0) }   # WM_ACTIVATE, WA_ACTIVE
  'deactivate' { Write-Inject 'deactivate'; Send-Posted 0x0006 ([IntPtr]0) ([IntPtr]0) } # WA_INACTIVE
  'minimize' { Write-Inject 'minimize'; [PerfNative]::ShowWindow($h, 6) | Out-Null }   # SW_MINIMIZE, activates the next window, never this one
  'restore' { Write-Inject 'restore'; [PerfNative]::ShowWindow($h, 4) | Out-Null }    # SW_SHOWNOACTIVATE
  'close' { Write-Inject 'close'; Send-Posted 0x0010 ([IntPtr]0) ([IntPtr]0) }        # WM_CLOSE
  'mark' { Write-Inject 'mark' }                                                       # only a time in -Log
  default { throw "unknown action $Action" }
}
