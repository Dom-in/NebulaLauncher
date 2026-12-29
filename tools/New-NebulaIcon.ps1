# Draws the logo and the icon from the launcher's own 3D « N ».
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
Add-Type -AssemblyName PresentationFramework,PresentationCore,WindowsBase,System.Xaml
$refs='PresentationFramework','PresentationCore','WindowsBase','System.Xaml'
Add-Type -Path (Join-Path $root 'NebulaVisuals.cs') -ReferencedAssemblies $refs
function Save($encoder,$bitmap,$path){ $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap)); $s=[IO.File]::Create($path); $encoder.Save($s); $s.Close() }
# Drawn four times too large, then reduced: smooth edges.
$p=New-Object NebulaGel 4.15; $v=$p.View; $v.Width=2048; $v.Height=2048
$v.Measure([Windows.Size]::new(2048,2048)); $v.Arrange([Windows.Rect]::new(0,0,2048,2048)); $v.UpdateLayout()
$big=New-Object Windows.Media.Imaging.RenderTargetBitmap 2048,2048,96,96,([Windows.Media.PixelFormats]::Pbgra32); $big.Render($v)
function Shrink($size,[bool]$tile){ $d=New-Object Windows.Media.DrawingVisual; [Windows.Media.RenderOptions]::SetBitmapScalingMode($d,'Fant'); $c=$d.RenderOpen()
  $r=[Windows.Rect]::new(0,0,$size,$size)
  if($tile){ $b=[Windows.Media.LinearGradientBrush]::new([Windows.Media.Color]::FromRgb(28,140,96),[Windows.Media.Color]::FromRgb(5,58,42),60); $c.DrawRoundedRectangle($b,$null,[Windows.Rect]::new($size*.03,$size*.03,$size*.94,$size*.94),$size*.22,$size*.22) }
  if($tile){ $r=[Windows.Rect]::new($size*.1,$size*.1,$size*.8,$size*.8) }; $c.DrawImage($big,$r); $c.Close(); $o=New-Object Windows.Media.Imaging.RenderTargetBitmap $size,$size,96,96,([Windows.Media.PixelFormats]::Pbgra32); $o.Render($d); return $o }
Save (New-Object Windows.Media.Imaging.PngBitmapEncoder) (Shrink 512 $false) (Join-Path $root 'assets\nebula-logo.png')
$sizes=256,128,64,48,32,16; $parts=@(); foreach($s in $sizes){ $m=New-Object IO.MemoryStream; $e=New-Object Windows.Media.Imaging.PngBitmapEncoder; $e.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create((Shrink $s $true))); $e.Save($m); $parts+=,$m.ToArray() }
$f=[IO.File]::Create((Join-Path $root 'assets\NebulaIcon.ico')); $b=New-Object IO.BinaryWriter $f; $b.Write([uint16]0);$b.Write([uint16]1);$b.Write([uint16]$sizes.Count); $at=6+16*$sizes.Count
for($i=0;$i -lt $sizes.Count;$i++){ $n=[byte]($sizes[$i] -band 255); $b.Write($n);$b.Write($n);$b.Write([uint16]0);$b.Write([uint16]1);$b.Write([uint16]32);$b.Write([uint32]$parts[$i].Length);$b.Write([uint32]$at); $at+=$parts[$i].Length }
foreach($x in $parts){$b.Write($x)}; $b.Dispose()
Get-ChildItem (Join-Path $root 'assets') | Select-Object Name,Length
