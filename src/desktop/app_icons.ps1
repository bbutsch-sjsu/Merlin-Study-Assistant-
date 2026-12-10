$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$paths = [Console]::In.ReadToEnd() | ConvertFrom-Json
Add-Type -AssemblyName System.Drawing
# Request the Shell icon and copy its premultiplied BGRA pixels before encoding.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class StudyIconRenderer {
    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItemImageFactory {
        void GetImage(Size size, uint flags, out IntPtr image);
    }

    [StructLayout(LayoutKind.Sequential)]
    struct BitmapHeader {
        public uint size;
        public int width, height;
        public ushort planes, bits;
        public uint compression, imageSize;
        public int xResolution, yResolution;
        public uint colors, importantColors;
    }

    [DllImport("shell32.dll", CharSet=CharSet.Unicode, PreserveSig=false)]
    static extern void SHCreateItemFromParsingName(string path, IntPtr bind, ref Guid iid,
        [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory factory);
    [DllImport("gdi32.dll")]
    static extern int GetDIBits(IntPtr dc, IntPtr bitmap, uint start, uint lines, IntPtr buffer,
        ref BitmapHeader header, uint colorMode);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr bitmap);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr window, IntPtr dc);

    public static Bitmap Render(string path) {
        var iid = typeof(IShellItemImageFactory).GUID;
        IShellItemImageFactory factory;
        SHCreateItemFromParsingName(path, IntPtr.Zero, ref iid, out factory);
        IntPtr image = IntPtr.Zero, dc = IntPtr.Zero;
        try {
            const uint iconOnly = 4;
            // Explorer's large-icon size avoids thumbnail frames on older icon resources.
            factory.GetImage(new Size(48,48), iconOnly, out image);
            dc = GetDC(IntPtr.Zero);
            var header = new BitmapHeader { size = (uint)Marshal.SizeOf(typeof(BitmapHeader)) };
            if (GetDIBits(dc,image,0,0,IntPtr.Zero,ref header,0)==0) return null;
            int width = header.width, height = Math.Abs(header.height);
            if (width<=0 || height<=0 || width>256 || height>256) return null;
            header = new BitmapHeader { size=header.size, width=width, height=-height, planes=1, bits=32 };
            var result = new Bitmap(width,height,PixelFormat.Format32bppPArgb);
            try {
                var data = result.LockBits(new Rectangle(0,0,width,height),ImageLockMode.WriteOnly,result.PixelFormat);
                try {
                    if (GetDIBits(dc,image,0,(uint)height,data.Scan0,ref header,0)!=height)
                        throw new InvalidOperationException("Could not read shell icon pixels.");
                } finally { result.UnlockBits(data); }
                return result;
            } catch { result.Dispose(); throw; }
        } finally {
            if (dc!=IntPtr.Zero) ReleaseDC(IntPtr.Zero,dc);
            if (image!=IntPtr.Zero) DeleteObject(image);
            Marshal.ReleaseComObject(factory);
        }
    }
}
"@
$result = @{}
foreach ($entry in $paths.PSObject.Properties) {
    $bitmap = $stream = $null
    try {
        $path = [string]$entry.Value
        if ($path -notmatch '^[A-Za-z]:[\\/]' -or ![IO.File]::Exists($path)) { continue }
        $bitmap = [StudyIconRenderer]::Render($path)
        if (!$bitmap) { continue }
        $stream = [IO.MemoryStream]::new()
        $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
        $result[$entry.Name] = [Convert]::ToBase64String($stream.ToArray())
    } catch { continue } finally {
        foreach ($item in $stream,$bitmap) { if ($item) { $item.Dispose() } }
    }
}
ConvertTo-Json -InputObject $result -Compress
