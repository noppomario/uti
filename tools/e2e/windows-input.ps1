# Mouse, keyboard, screenshots and what the desktop shows, for the e2e
# scenarios on Windows (windows.js). Each line of stdin is a command; answers
# each with "ok" and a result:
#   move X Y            the pointer, in pixels
#   play SEQUENCE       CODE:VALUE (evdev key or button, 1 down, 0 up) and ms
#   window              X Y of uti's window, with its shadow
#   screenshot PATH     the screen as .png or .jpg
#   minimize / restore  all windows
#   style               tells all windows that the light / dark style changed
#   tray icon|left|right   whether uti's icon is there; a click on it
#   menu                labels of the open native menu, as JSON
# With -Size WxH it only sets the screen's size and prints the size of its
# part without the taskbar.
param([string] $Size)
$ErrorActionPreference = "Stop"
# Compiled once per version of this file: a busy runner took over 30 s.
$library = Join-Path $env:TEMP "uti-e2e-$([IO.File]::GetLastWriteTimeUtc($PSCommandPath).Ticks).dll"
if (-not (Test-Path $library)) {
    Add-Type -OutputAssembly $library -ReferencedAssemblies System.Drawing, System.Windows.Forms -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;

public static class Desktop {
    [StructLayout(LayoutKind.Sequential)] struct MouseInput { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Sequential)] struct KeyInput { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Explicit)] struct Union { [FieldOffset(0)] public MouseInput mouse; [FieldOffset(0)] public KeyInput key; }
    [StructLayout(LayoutKind.Sequential)] struct Input { public uint type; public Union u; }
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int left, top, right, bottom; }
    [StructLayout(LayoutKind.Sequential)] struct IconId { public uint size; public IntPtr hwnd; public uint id; public Guid guid; }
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
    delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint count, Input[] inputs, int size);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message, IntPtr w, string l, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr menu);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuString(IntPtr menu, uint item, StringBuilder text, int max, uint flags);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string device, int mode, ref DevMode result);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettings(ref DevMode mode, uint flags);
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref IconId id, out Rect rect);

    const uint TrayMessage = 0x8000 + 3; // WM_APP_TRAY of uti

    static void Send(Input input) {
        if (SendInput(1, new[] { input }, Marshal.SizeOf(typeof(Input))) != 1)
            throw new Exception("SendInput failed: " + Marshal.GetLastWin32Error());
    }

    static void Mouse(uint flags) {
        var input = new Input();
        input.u.mouse.flags = flags;
        Send(input);
    }

    // Scan codes are evdev's up to 88; the others have the extended flag.
    static readonly Dictionary<int, ushort> Extended = new Dictionary<int, ushort> {
        { 97, 0x1D }, { 103, 0x48 }, { 105, 0x4B }, { 106, 0x4D }, { 108, 0x50 }, { 111, 0x53 }, { 127, 0x5D },
    };

    static void Play(int code, bool down) {
        if (code == 0x110) { Mouse(down ? 0x2u : 0x4u); return; }
        if (code == 0x111) { Mouse(down ? 0x8u : 0x10u); return; }
        var input = new Input { type = 1 };
        ushort scan;
        bool extended = Extended.TryGetValue(code, out scan);
        input.u.key.scan = extended ? scan : (ushort)code;
        input.u.key.flags = 0x8u | (extended ? 0x1u : 0u) | (down ? 0u : 0x2u);
        Send(input);
    }

    static List<IntPtr> Windows(string cls, string title) {
        var found = new List<IntPtr>();
        EnumWindows((hwnd, l) => {
            var name = new StringBuilder(200);
            if (cls != null) GetClassName(hwnd, name, 200); else GetWindowText(hwnd, name, 200);
            if (IsWindowVisible(hwnd) && name.ToString() == (cls ?? title)) found.Add(hwnd);
            return true;
        }, IntPtr.Zero);
        return found;
    }

    static void Screenshot(string path) {
        var bounds = Screen.PrimaryScreen.Bounds;
        using (var bitmap = new Bitmap(bounds.Width, bounds.Height))
        using (var graphics = Graphics.FromImage(bitmap)) {
            graphics.CopyFromScreen(bounds.Location, Point.Empty, bounds.Size);
            bitmap.Save(path, path.EndsWith(".jpg") ? ImageFormat.Jpeg : ImageFormat.Png);
        }
    }

    static void ShellCall(string method) {
        var type = Type.GetTypeFromProgID("Shell.Application");
        type.InvokeMember(method, System.Reflection.BindingFlags.InvokeMethod, null, Activator.CreateInstance(type), null);
    }

    static string Tray(string what) {
        var hwnd = FindWindow("io.github.noppomario.uti.Desktop", null);
        if (what == "icon") {
            var id = new IconId { hwnd = hwnd, id = 1 };
            id.size = (uint)Marshal.SizeOf(typeof(IconId));
            Rect rect;
            return Shell_NotifyIconGetRect(ref id, out rect) == 0 ? "true" : "false";
        }
        // What Explorer sends for a click on the icon.
        PostMessage(hwnd, TrayMessage, (IntPtr)1, (IntPtr)(what == "left" ? 0x202 : 0x205));
        return "";
    }

    static string Menu() {
        var windows = Windows("#32768", null);
        if (windows.Count == 0) return "[]";
        var menu = SendMessage(windows[0], 0x1E1, IntPtr.Zero, IntPtr.Zero); // MN_GETHMENU
        var labels = new List<string>();
        for (uint i = 0; i < GetMenuItemCount(menu); i++) {
            var text = new StringBuilder(200);
            if (GetMenuString(menu, i, text, 200, 0x400) == 0) continue;
            var label = new StringBuilder();
            foreach (var c in text.ToString()) label.Append(c < 128 ? c.ToString() : "\\u" + ((int)c).ToString("x4"));
            labels.Add("\"" + label + "\"");
        }
        return "[" + string.Join(",", labels) + "]";
    }

    static string Do(string line) {
        var words = line.Split(' ');
        switch (words[0]) {
            case "move":
                SetCursorPos(int.Parse(words[1]), int.Parse(words[2]));
                Mouse(0x1);
                return "";
            case "play":
                for (int i = 1; i < words.Length; i++) {
                    var parts = words[i].Split(':');
                    if (parts.Length == 1) Thread.Sleep(int.Parse(parts[0]));
                    else Play(int.Parse(parts[0]), parts[1] == "1");
                }
                return "";
            case "window":
                var windows = Windows(null, "uti");
                if (windows.Count == 0) throw new Exception("uti shows no window");
                Rect rect;
                GetWindowRect(windows[0], out rect);
                return rect.left + " " + rect.top;
            case "screenshot": Screenshot(line.Substring(11)); return "";
            case "minimize": ShellCall("MinimizeAll"); return "";
            case "restore": ShellCall("UndoMinimizeALL"); return "";
            case "style":
                IntPtr ignored; // WM_SETTINGCHANGE to HWND_BROADCAST
                SendMessageTimeout((IntPtr)0xFFFF, 0x1A, IntPtr.Zero, "ImmersiveColorSet", 2, 500, out ignored);
                return "";
            case "tray": return Tray(words[1]);
            case "menu": return Menu();
        }
        throw new Exception("unknown command");
    }

    public static void Loop() {
        SetProcessDPIAware();
        Console.WriteLine("ok");
        string line;
        while ((line = Console.ReadLine()) != null) {
            string answer;
            try { answer = "ok " + Do(line); }
            catch (Exception e) { answer = e.Message.Replace("\r\n", " ") + " (" + line + ")"; }
            Console.WriteLine(answer);
        }
    }

    public static string Resize(uint width, uint height) {
        var mode = new DevMode();
        mode.size = (ushort)Marshal.SizeOf(typeof(DevMode));
        EnumDisplaySettings(null, -1, ref mode);
        if (mode.width != width || mode.height != height) {
            mode.width = width;
            mode.height = height;
            mode.fields = 0x80000 | 0x100000;
            int result = ChangeDisplaySettings(ref mode, 0);
            if (result != 0) throw new Exception("no " + width + "x" + height + ": " + result);
            Thread.Sleep(2000);
        }
        var area = Screen.PrimaryScreen.WorkingArea;
        return area.Width + "x" + area.Height;
    }
}
'@
}
Add-Type -Path $library
if ($Size) {
    $width, $height = $Size.Split("x")
    [Desktop]::Resize($width, $height)
} else {
    [Desktop]::Loop()
}
