# Sets the size of the screen (WxH) and prints the size of its part without
# the taskbar.
param([Parameter(Mandatory)] [string] $Size)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class Display {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct DevMode {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string device;
        public ushort specVersion, driverVersion, size, driverExtra;
        public uint fields;
        public int x, y;
        public uint orientation, fixedOutput;
        public short color, duplex, yResolution, ttOption, collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string form;
        public ushort logPixels;
        public uint bitsPerPixel, width, height, displayFlags, frequency;
        public uint icmMethod, icmIntent, mediaType, ditherType, reserved1, reserved2, panningWidth, panningHeight;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string device, int mode, ref DevMode result);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettings(ref DevMode mode, uint flags);

    public static void Resize(uint width, uint height) {
        var mode = new DevMode();
        mode.size = (ushort)Marshal.SizeOf(typeof(DevMode));
        EnumDisplaySettings(null, -1, ref mode);
        if (mode.width == width && mode.height == height) return;
        mode.width = width;
        mode.height = height;
        mode.fields = 0x80000 | 0x100000;
        int result = ChangeDisplaySettings(ref mode, 0);
        if (result != 0) throw new Exception("no " + width + "x" + height + ": " + result);
        Thread.Sleep(2000);
    }
}
'@
$width, $height = $Size.Split("x")
[Display]::Resize($width, $height)
$area = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
"$($area.Width)x$($area.Height)"
