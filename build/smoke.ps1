param(
    [Parameter(Mandatory)][string]$Executable,
    [switch]$TestExchange,
    [string]$Output = (Join-Path $PSScriptRoot '..\tmp\screens')
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class PowerTest {
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd,int cmd);
    [StructLayout(LayoutKind.Sequential)] struct GuiInfo {
        public int size, flags;
        public IntPtr active, focus, capture, menuOwner, moveSize, caret;
        public int left, top, right, bottom;
    }
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GuiInfo info);
    public static bool MenuOpen(IntPtr hwnd) {
        uint pid;
        var info = new GuiInfo { size = Marshal.SizeOf(typeof(GuiInfo)) };
        return GetGUIThreadInfo(GetWindowThreadProcessId(hwnd, out pid), ref info)
            && (info.flags & 4) != 0 && info.menuOwner == hwnd;
    }
    delegate bool Callback(IntPtr window,IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr window,Callback callback,IntPtr data);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr window,StringBuilder name,int len);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr window);
    public static IntPtr Filename(IntPtr popup) {
        IntPtr found=IntPtr.Zero;
        EnumChildWindows(popup,delegate(IntPtr c,IntPtr data){
            if(!IsWindowVisible(c)) return true;
            StringBuilder cls=new StringBuilder(100);
            GetClassNameW(c,cls,100);
            if(cls.ToString()=="Edit"){
                if(GetDlgCtrlID(c)==1001 || GetDlgCtrlID(c)==1148 || GetDlgCtrlID(c)==1152){ found=c; return false; }
            }
            return true;
        },IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr dpiContext);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr window, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window,IntPtr dc,uint flags);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window,out Box area);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window,int msg,IntPtr w,IntPtr l);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr window,int msg,IntPtr w,StringBuilder l);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern int GetSystemMetricsForDpi(int index, uint dpi);
    [DllImport("user32.dll", EntryPoint="SendMessageW")] public static extern IntPtr GetIconMessage(IntPtr hwnd, int msg, IntPtr role, IntPtr dpi);
    [StructLayout(LayoutKind.Sequential)] public struct Box { public int x,y,width,height; }
}
'@
function Test-PowerTray {
    $null=[PowerTest]::ShowWindow($hwnd,0)
    if ([PowerTest]::IsWindowVisible($hwnd)) {throw 'Expected hidden preview'}
    $null=[PowerTest]::PostMessageW($hwnd,0x8001,1,0x202)
    for ($i=0; $i -lt 50 -and ![PowerTest]::IsWindowVisible($hwnd); $i++) { Start-Sleep -Milliseconds 40 }
    if (![PowerTest]::IsWindowVisible($hwnd) -or [PowerTest]::MenuOpen($hwnd)) {throw 'Left click did not restore the window'}
    foreach ($click in 0x205,0x7b) {
        $null=[PowerTest]::PostMessageW($hwnd,0x8001,1,$click)
        for ($i=0; $i -lt 50 -and ![PowerTest]::MenuOpen($hwnd); $i++) { Start-Sleep -Milliseconds 40 }
        if (![PowerTest]::MenuOpen($hwnd)) { throw "Tray menu did not open ($click)" }
        $null=[PowerTest]::PostMessageW($hwnd,0x1f,0,0)
        for ($i=0; $i -lt 50 -and [PowerTest]::MenuOpen($hwnd); $i++) { Start-Sleep -Milliseconds 40 }
        if ([PowerTest]::MenuOpen($hwnd)) { throw "Tray menu did not close ($click)" }
    }
    "Left and right tray clicks passed."
}

function Get-PowerControl([int]$Id) {
    for ($i=0;$i -lt 20;$i++) {
        $button=[PowerTest]::GetDlgItem($hwnd,$Id)
        if ($button -ne [IntPtr]::Zero -and [PowerTest]::IsWindowVisible($button)) {return $button}
        Start-Sleep -Milliseconds 80
    }
    Save-PowerScreen 'missing-control'
    throw "Missing control $Id"
}
function Invoke-PowerButton([int]$Id) {
    $button=Get-PowerControl $Id
    if (![PowerTest]::PostMessageW($button,0xf5,0,0)) {throw "Button $Id did not respond"}
    Start-Sleep -Milliseconds 240
}
function Get-PowerDialog {
    for ($i=0;$i -lt 50;$i++) {
        $popup=[PowerTest]::GetLastActivePopup($hwnd)
        if ($popup -ne $hwnd -and [PowerTest]::IsWindowVisible($popup)) {break}
        Start-Sleep -Milliseconds 100
    }
    $ownerId=[uint32]0
    $null=[PowerTest]::GetWindowThreadProcessId($popup,[ref]$ownerId)
    if ($ownerId -ne $test.Id -or $popup -eq $hwnd) {throw 'Expected the test file dialog'}
    Start-Sleep -Milliseconds 450
    return $popup
}
function Set-PowerTestName([string]$Name) {
    $popup=Get-PowerDialog
    $edit=[PowerTest]::GetDlgItem($popup,101)
    if($edit -eq [IntPtr]::Zero) {throw 'Expected test name field'}
    $null=[PowerTest]::SendMessageW($edit,12,0,[Text.StringBuilder]::new($Name))
    $null=[PowerTest]::PostMessageW([PowerTest]::GetDlgItem($popup,1),0xf5,0,0)
    Start-Sleep -Milliseconds 350
    if([PowerTest]::IsWindowVisible($popup)) {throw 'Test name prompt did not close'}
}
function Invoke-PowerExchange([int]$Id,[string]$Path) {
    Invoke-PowerButton $Id
    $popup=Get-PowerDialog
    $ok=[PowerTest]::GetDlgItem($popup,1)
    if ($ok -eq [IntPtr]::Zero) {throw 'Missing file dialog action'}
    $combo=[PowerTest]::GetDlgItem($popup,1148)
    $edit=[PowerTest]::Filename($popup)
    if($edit -eq [IntPtr]::Zero) { $edit=[PowerTest]::GetDlgItem($popup,1152) }
    if($edit -eq [IntPtr]::Zero) {throw "Missing file name field in dialog $popup, combo $combo"}
    $null=[PowerTest]::SendMessageW($edit,12,0,[Text.StringBuilder]::new($Path))
    $check=[Text.StringBuilder]::new(2048)
    $null=[PowerTest]::SendMessageW($edit,13,2048,$check)
    if ($check.ToString() -cne $Path) {throw 'Could not set test path'}
    Start-Sleep -Milliseconds 150
    $null=[PowerTest]::PostMessageW($ok,0xf5,0,0)
    for ($i=0;$i -lt 50;$i++) {
        if (![PowerTest]::IsWindowVisible($popup)) {break}
        Start-Sleep -Milliseconds 100
    }
    if ([PowerTest]::IsWindowVisible($popup)) {
        $null=[PowerTest]::PostMessageW($popup,16,0,0)
        throw 'File dialog did not close'
    }
    Start-Sleep -Milliseconds 300
}
function Assert-PowerLabel([int]$Id,[string]$Expected) {
    $text=[Text.StringBuilder]::new(200)
    $null=[PowerTest]::SendMessageW((Get-PowerControl $Id),13,200,$text)
    if ($text.ToString() -cne $Expected) {throw "Expected $Expected, got $text"}
}
function Save-PowerScreen([string]$Name) {
    $rect=[PowerTest+Box]::new()
    $null=[PowerTest]::GetClientRect($hwnd,[ref]$rect)
    $bmp=[Drawing.Bitmap]::new($rect.width,$rect.height)
    $g=[Drawing.Graphics]::FromImage($bmp)
    $dc=$g.GetHdc()
    try { if (![PowerTest]::PrintWindow($hwnd,$dc,3)) {throw 'Could not render the preview'} }
    finally { $g.ReleaseHdc($dc); $g.Dispose() }
    $bmp.Save((Join-Path $Output "$Name.png"),[Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}
$null=New-Item -ItemType Directory -Force -Path $Output
$context=[PowerTest]::SetThreadDpiAwarenessContext(-4)
$test=Start-Process -FilePath $Executable -ArgumentList '--demo-native' -PassThru -WindowStyle Hidden
try {
    for ($i=0;$i -lt 50;$i++) {
        $test.Refresh()
        if ($test.HasExited) {throw "Preview exited early ($($test.ExitCode))"}
        $hwnd=$test.MainWindowHandle
        if ($hwnd -ne [IntPtr]::Zero) {break}
        Start-Sleep -Milliseconds 100
    }
    if ($hwnd -eq [IntPtr]::Zero) {throw 'No preview window'}
    Start-Sleep -Milliseconds 300
    $dpi=[PowerTest]::GetDpiForWindow($hwnd)
    foreach ($role in 0,1) {
        $size=[PowerTest]::GetSystemMetricsForDpi(@(49,11)[$role],$dpi)
        $handle=[PowerTest]::GetIconMessage($hwnd,0x7f,$role,$dpi)
        if ($handle -eq [IntPtr]::Zero) {throw "Missing window icon for role $role"}
        $icon=[Drawing.Icon]::FromHandle($handle)
        try {
            if ($icon.Width -ne $size -or $icon.Height -ne $size) {throw "Expected $size px icon, got $($icon.Width)"}
            $frame=$icon.ToBitmap()
            try { $frame.Save((Join-Path $Output "icon-$size.png"),[Drawing.Imaging.ImageFormat]::Png) }
            finally { $frame.Dispose() }
        } finally { $icon.Dispose() }
        "Window icon $role verified at $size px ($dpi DPI)."
    }
    Assert-PowerLabel 11 'Historie'
    Test-PowerTray
    Save-PowerScreen 'overview-cs'
    Invoke-PowerButton 16
    Assert-PowerLabel 16 'Zrušit porovnání'
    Invoke-PowerButton 16
    Invoke-PowerButton 13
    Save-PowerScreen 'settings-cs'
    Invoke-PowerButton 28
    Assert-PowerLabel 11 'History'
    Invoke-PowerButton 36
    Test-PowerTray
    Assert-PowerLabel 29 'Off'
    Invoke-PowerButton 29
    Assert-PowerLabel 29 'On'
    Assert-PowerLabel 30 'On'
    Invoke-PowerButton 30
    Assert-PowerLabel 30 'Off'
    Invoke-PowerButton 30
    Assert-PowerLabel 30 'On'
    Invoke-PowerButton 35
    Save-PowerScreen 'settings'
    Invoke-PowerButton 10
    Save-PowerScreen 'overview'
    Invoke-PowerButton 42
    Assert-PowerLabel 47 '1-minute average'
    Invoke-PowerButton 47
    Invoke-PowerButton 44
    Assert-PowerLabel 44 'GPU    ↓'
    Save-PowerScreen 'apps'
    Invoke-PowerButton 49
    Invoke-PowerButton 48
    Invoke-PowerButton 45
    Assert-PowerLabel 45 'I/O  ·  MB/s    ↓'
    Invoke-PowerButton 43
    Invoke-PowerButton 46
    Invoke-PowerButton 10
    if ($TestExchange) {
        $csv=Join-Path (Get-Item $Output).FullName ("test-"+[guid]::NewGuid().ToString()+".csv")
        Invoke-PowerExchange 14 $csv
        $data=Import-Csv $csv -Delimiter ';'
        if ($data.Count -ne 181 -or !$data[0].Baterie_W -or $data[0].Charge_W) {throw 'Readings CSV failed'}
    }
    Invoke-PowerButton 61
    Assert-PowerLabel 63 'Start test'
    Save-PowerScreen 'compare-empty'
    Invoke-PowerButton 63
    Set-PowerTestName 'Workload'
    Assert-PowerLabel 63 'Cancel test'
    Save-PowerScreen 'compare-running'
    Invoke-PowerButton 63
    Invoke-PowerButton 64
    Set-PowerTestName 'Reading'
    Assert-PowerLabel 66 'Reading'
    if ($TestExchange) {
        Invoke-PowerExchange 65 $csv
        Set-PowerTestName 'Writing'
        Assert-PowerLabel 67 'Writing'
        Invoke-PowerButton 68
        Assert-PowerLabel 66 'Writing'
        Assert-PowerLabel 67 'Reading'
        Save-PowerScreen 'compare'
        $report=Join-Path (Get-Item $Output).FullName ("reports-"+[guid]::NewGuid().ToString()+".csv")
        Invoke-PowerExchange 14 $report
        $data=Import-Csv $report -Delimiter ';'
        if ($data.Count -ne 2 -or $data[0].Slot -ne 'B' -or $data[1].Test -ne 'Writing' -or [double]$data[0].Duration_s -ne 180 -or [double]$data[1].Duration_s -ne 900) {throw 'Report CSV mismatch'}
    }
    Invoke-PowerButton 11
    Assert-PowerLabel 18 'Battery draw'
    Assert-PowerLabel 69 'Previous chart'
    Invoke-PowerButton 69
    Assert-PowerLabel 58 'Back to live'
    Assert-PowerLabel 14 'Export CSV'
    Save-PowerScreen 'recovered'
    if ($TestExchange) {
        $prior=Join-Path (Get-Item $Output).FullName ("prior-"+[guid]::NewGuid().ToString()+".csv")
        Invoke-PowerExchange 14 $prior
        if (@(Import-Csv $prior -Delimiter ';').Count -ne 91) {throw 'Expected the previous chart only'}
    }
    Invoke-PowerButton 58
    Assert-PowerLabel 69 'Previous chart'
    Invoke-PowerButton 20
    Assert-PowerLabel 57 'Open CSV'
    Invoke-PowerButton 59
    Assert-PowerLabel 59 'Clear selection'
    Save-PowerScreen 'history'
    Invoke-PowerButton 59
    Assert-PowerLabel 59 'Find peak'
    $point=([int](270*$dpi/96) -shl 16) + [int](557*$dpi/96)
    $null=[PowerTest]::PostMessageW($hwnd,0x201,1,$point)
    Start-Sleep -Milliseconds 250
    Assert-PowerLabel 59 'Clear selection'
    if ($TestExchange) {
        Invoke-PowerExchange 57 $csv
        Assert-PowerLabel 58 'Back to live'
        Assert-PowerLabel 60 'All'
        Invoke-PowerButton 19
        Invoke-PowerButton 60
        Assert-PowerLabel 18 'Battery draw'
        Invoke-PowerButton 59
        Assert-PowerLabel 59 'Clear selection'
        Save-PowerScreen 'imported'
        Invoke-PowerButton 58
        Assert-PowerLabel 57 'Open CSV'
        Assert-PowerLabel 14 'Export CSV'
    }
    Invoke-PowerButton 21
    Invoke-PowerButton 22
    Invoke-PowerButton 19
    Invoke-PowerButton 12
    Assert-PowerLabel 24 'Start F as admin'
    Save-PowerScreen 'ssd'
    if ($TestExchange) {
        $csv=Join-Path (Get-Item $Output).FullName ("ssd-"+[guid]::NewGuid().ToString()+".csv")
        Invoke-PowerExchange 14 $csv
        $data=Import-Csv $csv -Delimiter ';'
        if ($data.Count -ne 10 -or $data[0].State -ne 'D0') {throw 'SSD CSV failed'}
    }
    Invoke-PowerButton 25
    Invoke-PowerButton 13
    Invoke-PowerButton 33
    Invoke-PowerButton 27
    Assert-PowerLabel 11 'Historie'
    Invoke-PowerButton 11
    Assert-PowerLabel 69 'Minulý graf'
    Save-PowerScreen 'dark-cs'
    Invoke-PowerButton 69
    Assert-PowerLabel 58 'Zpět na živá data'
    Save-PowerScreen 'recovered-cs'
    Invoke-PowerButton 58
    Invoke-PowerButton 42
    Save-PowerScreen 'apps-cs'
    Invoke-PowerButton 61
    Save-PowerScreen 'compare-cs'
    'Languages, comparison, themes, process ranking, chart selection, intervals, SSD timers and ranges passed.'
}
finally {
    if ($hwnd -ne [IntPtr]::Zero) { $null=[PowerTest]::PostMessageW($hwnd,0x8002,4,0) }
    if (!$test.WaitForExit(3000)) { $test.Kill() }
    $null=[PowerTest]::SetThreadDpiAwarenessContext($context)
}
