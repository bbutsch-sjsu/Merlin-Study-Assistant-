$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$paths = [Console]::In.ReadToEnd() | ConvertFrom-Json
Add-Type -AssemblyName System.Drawing
# Draw through Windows so older AND-mask icons retain their transparent pixels.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Runtime.InteropServices;
public static class StudyIconRenderer {
    [DllImport("user32.dll")]
    static extern bool DrawIconEx(IntPtr dc,int x,int y,IntPtr icon,int w,int h,uint step,IntPtr brush,uint flags);
    static Bitmap Draw(Icon icon, Color background) {
        var b = new Bitmap(32,32);
        using(var g=Graphics.FromImage(b)) {
            g.Clear(background);
            var dc=g.GetHdc();
            try { if (!DrawIconEx(dc,0,0,icon.Handle,32,32,0,IntPtr.Zero,3)) throw new InvalidOperationException(); }
            finally { g.ReleaseHdc(dc); }
        }
        return b;
    }
    static int Straight(int c,int a) { return Math.Min(255,(c*255+a/2)/a); }
    public static Bitmap Render(Icon icon) {
        using(var dark=Draw(icon,Color.Black))
        using(var light=Draw(icon,Color.White)) {
            var result=new Bitmap(32,32);
            for(int y=0;y<32;y++) for(int x=0;x<32;x++) {
                var d=dark.GetPixel(x,y); var l=light.GetPixel(x,y);
                int a=Math.Max(0,Math.Min(255,255-(l.R-d.R+l.G-d.G+l.B-d.B)/3));
                if(a!=0) result.SetPixel(x,y,Color.FromArgb(a,Straight(d.R,a),Straight(d.G,a),Straight(d.B,a)));
            }
            return result;
        }
    }
}
"@
$result = @{}
foreach ($entry in $paths.PSObject.Properties) {
    $icon = $source = $bitmap = $stream = $null
    try {
        $path = [string]$entry.Value
        if ($path -notmatch '^[A-Za-z]:[\\/]' -or ![IO.File]::Exists($path)) { continue }
        $icon = [Drawing.Icon]::ExtractAssociatedIcon($path)
        if (!$icon) { continue }
        $bitmap = [StudyIconRenderer]::Render($icon)
        $stream = [IO.MemoryStream]::new()
        $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
        $result[$entry.Name] = [Convert]::ToBase64String($stream.ToArray())
    } catch { continue } finally {
        foreach ($item in $stream,$bitmap,$source,$icon) { if ($item) { $item.Dispose() } }
    }
}
ConvertTo-Json -InputObject $result -Compress
