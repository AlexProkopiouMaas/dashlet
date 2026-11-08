// Read-only native evidence for the disposable hosted-runner smoke test.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class DashletInstallerWindows {
    delegate bool Visitor(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visitor visitor, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
    [DllImport("user32.dll", EntryPoint="GetWindowLongW")] static extern int GetWindowLong(IntPtr window, int index);
    public sealed class Panel {
        public string Handle;
        public bool Visible, ToolWindow, AppWindow;
    }
    public static Panel[] Panels(int processId) {
        var result = new List<Panel>();
        EnumWindows((window, data) => {
            uint owner; GetWindowThreadProcessId(window, out owner);
            if (owner != processId) return true;
            var title = new StringBuilder(128); GetWindowText(window, title, 128);
            if (!title.ToString().Equals("dashlet", StringComparison.OrdinalIgnoreCase)) return true;
            int style = GetWindowLong(window, -20);
            result.Add(new Panel { Handle = window.ToString(), Visible = IsWindowVisible(window),
                ToolWindow = (style & 0x80) != 0, AppWindow = (style & 0x40000) != 0 });
            return true;
        }, IntPtr.Zero);
        return result.ToArray();
    }
}
