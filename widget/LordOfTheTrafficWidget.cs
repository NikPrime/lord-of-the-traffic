using System;
using System.Diagnostics;
using System.IO;
using System.IO.Pipes;
using System.Net;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using System.Windows.Threading;
using Microsoft.Win32;
using WinForms = System.Windows.Forms;
using Drawing = System.Drawing;

namespace LordOfTheTrafficWidget
{
    public class WidgetApp
    {
        private static readonly string AppDir = System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Lord of the traffic");
        private static readonly string MainExe = System.IO.Path.Combine(AppDir, "Lord of the traffic.exe");
        private static readonly string IconPath = System.IO.Path.Combine(AppDir, "lord-of-the-traffic.ico");
        private const string ProxyAddr = "127.0.0.1:7897";
        private const string ControllerUrl = "http://127.0.0.1:9097/configs";
        private const string ControllerSecret = "set-your-secret";
        private const string DefaultBypass = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>";
        private static readonly string VergeYamlPath = System.IO.Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            @"io.github.clash-verge-rev.clash-verge-rev\verge.yaml"
        );

        private const int INTERNET_OPTION_SETTINGS_CHANGED = 39;
        private const int INTERNET_OPTION_REFRESH = 37;

        private const byte VK_CONTROL = 0x11;
        private const byte VK_MENU = 0x12;    // Alt
        private const byte VK_SHIFT = 0x10;
        private const byte VK_F9 = 0x78;      // toggle_system_proxy
        private const byte VK_F10 = 0x79;     // toggle_tun_mode
        private const uint KEYEVENTF_KEYUP = 0x0002;

        [DllImport("wininet.dll", SetLastError = true)]
        private static extern bool InternetSetOption(IntPtr hInternet, int dwOption, IntPtr lpBuffer, int dwBufferLength);

        [DllImport("user32.dll", SetLastError = true)]
        private static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);

        private static Window _window;
        private static Border _card;
        private static Border _hideBtn;
        private static Ellipse _outerRing;
        private static Ellipse _innerCircle;
        private static System.Windows.Shapes.Path _powerArc;
        private static Line _powerLine;
        private static TextBlock _statusText;
        private static Ellipse _statusDot;
        private static DropShadowEffect _ringGlow;

        private static MenuItem _ctxTunItem;
        private static MenuItem _ctxProxyItem;

        private static WinForms.NotifyIcon _trayIcon;
        private static WinForms.ToolStripMenuItem _trayShowHideItem;
        private static WinForms.ToolStripMenuItem _trayTunItem;
        private static WinForms.ToolStripMenuItem _trayProxyItem;

        private static bool _isTunOn;
        private static bool _isProxyOn;
        private static bool _isOn;
        private static bool _preferTun = false;
        private static bool _isDragging;
        private static bool _isRefreshing;
        private static Point _mouseDownPos;
        private static Point _windowStartPos;

        private const string SingleInstanceMutexName = "LordOfTheTrafficDesktopWidgetSingleInstance";
        private const string ShowWidgetEventName = "LordOfTheTrafficDesktopWidgetShowEvent";

        [STAThread]
        public static void Main()
        {
            try
            {
                bool createdNew;
                using (var mutex = new Mutex(true, SingleInstanceMutexName, out createdNew))
                {
                    if (!createdNew)
                    {
                        try
                        {
                            using (var showEvent = EventWaitHandle.OpenExisting(ShowWidgetEventName))
                            {
                                showEvent.Set();
                            }
                        }
                        catch { }
                        return;
                    }

                    using (var showEvent = new EventWaitHandle(false, EventResetMode.AutoReset, ShowWidgetEventName))
                    {
                        var app = new Application();
                        app.ShutdownMode = ShutdownMode.OnExplicitShutdown;
                        app.DispatcherUnhandledException += (s, e) =>
                        {
                            try { File.WriteAllText(System.IO.Path.Combine(AppDir, "widget-error.log"), e.Exception.ToString()); } catch { }
                            e.Handled = true;
                        };
                        app.Exit += (s, e) => DisposeTrayIcon();

                        _window = BuildWindow();
                        SetupTrayIcon();
                        ApplyVisualState(false, false);
                        RefreshStateAsync();

                        var listener = new Thread(() =>
                        {
                            while (true)
                            {
                                try
                                {
                                    if (!showEvent.WaitOne()) break;
                                    if (_window != null)
                                    {
                                        _window.Dispatcher.BeginInvoke(new Action(ShowWidget));
                                    }
                                }
                                catch { break; }
                            }
                        }) { IsBackground = true };
                        listener.Start();

                        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(750) };
                        timer.Tick += (s, e) => RefreshStateAsync();
                        timer.Start();

                        StartPipeBridge();

                        _window.Show();
                        _window.Activate();
                        app.Run();
                    }
                }
            }
            catch (Exception ex)
            {
                try { File.WriteAllText(System.IO.Path.Combine(AppDir, "widget-error.log"), ex.ToString()); } catch { }
            }
        }

        private static void SetupTrayIcon()
        {
            _trayIcon = new WinForms.NotifyIcon();
            try
            {
                if (File.Exists(IconPath))
                    _trayIcon.Icon = new Drawing.Icon(IconPath);
                else
                    _trayIcon.Icon = Drawing.SystemIcons.Shield;
            }
            catch
            {
                _trayIcon.Icon = Drawing.SystemIcons.Shield;
            }

            _trayIcon.Text = "Lord of the traffic вЂ” Р’РёРґР¶РµС‚";
            _trayIcon.Visible = true;

            var trayMenu = new WinForms.ContextMenuStrip();

            _trayShowHideItem = new WinForms.ToolStripMenuItem("РЎРєСЂС‹С‚СЊ РІРёРґР¶РµС‚");
            _trayShowHideItem.Click += (s, e) => _window.Dispatcher.BeginInvoke(new Action(ToggleWidgetVisibility));

            var trayToggleVpn = new WinForms.ToolStripMenuItem("Р’РєР» / Р’С‹РєР» VPN");
            trayToggleVpn.Click += (s, e) => _window.Dispatcher.BeginInvoke(new Action(ToggleVpn));

            _trayTunItem = new WinForms.ToolStripMenuItem("Р РµР¶РёРј TUN (РІРµСЃСЊ РџРљ)") { CheckOnClick = false };
            _trayTunItem.Click += (s, e) => _window.Dispatcher.BeginInvoke(new Action(ToggleTunMode));

            _trayProxyItem = new WinForms.ToolStripMenuItem("РЎРёСЃС‚РµРјРЅС‹Р№ РїСЂРѕРєСЃРё") { CheckOnClick = false };
            _trayProxyItem.Click += (s, e) => _window.Dispatcher.BeginInvoke(new Action(ToggleProxyMode));

            var trayOpenApp = new WinForms.ToolStripMenuItem("РћС‚РєСЂС‹С‚СЊ Lord of the traffic");
            trayOpenApp.Click += (s, e) => LaunchMainApp();

            var trayExit = new WinForms.ToolStripMenuItem("Р—Р°РєСЂС‹С‚СЊ РІРёРґР¶РµС‚");
            trayExit.Click += (s, e) => _window.Dispatcher.BeginInvoke(new Action(() =>
            {
                DisposeTrayIcon();
                Application.Current.Shutdown();
            }));

            trayMenu.Items.Add(_trayShowHideItem);
            trayMenu.Items.Add(new WinForms.ToolStripSeparator());
            trayMenu.Items.Add(trayToggleVpn);
            trayMenu.Items.Add(_trayTunItem);
            trayMenu.Items.Add(_trayProxyItem);
            trayMenu.Items.Add(new WinForms.ToolStripSeparator());
            trayMenu.Items.Add(trayOpenApp);
            trayMenu.Items.Add(trayExit);

            _trayIcon.ContextMenuStrip = trayMenu;
            _trayIcon.MouseClick += (s, e) =>
            {
                if (e.Button == WinForms.MouseButtons.Left)
                {
                    _window.Dispatcher.BeginInvoke(new Action(ToggleWidgetVisibility));
                }
            };
        }

        private static void DisposeTrayIcon()
        {
            try
            {
                if (_trayIcon != null)
                {
                    _trayIcon.Visible = false;
                    _trayIcon.Dispose();
                    _trayIcon = null;
                }
            }
            catch { }
        }

        private static void ToggleWidgetVisibility()
        {
            if (_window == null) return;
            if (_window.IsVisible)
            {
                _window.Hide();
                if (_trayShowHideItem != null) _trayShowHideItem.Text = "РџРѕРєР°Р·Р°С‚СЊ РІРёРґР¶РµС‚";
            }
            else
            {
                _window.Show();
                _window.Activate();
                if (_trayShowHideItem != null) _trayShowHideItem.Text = "РЎРєСЂС‹С‚СЊ РІРёРґР¶РµС‚";
            }
        }

        private static void ShowWidget()
        {
            if (_window == null) return;
            var area = SystemParameters.WorkArea;
            if (_window.Left < area.Left - 50 || _window.Left > area.Right - 20 || _window.Top < area.Top - 50 || _window.Top > area.Bottom - 20)
            {
                PlaceTopRight(_window);
            }
            _window.Show();
            _window.WindowState = WindowState.Normal;
            _window.Topmost = true;
            _window.Activate();
            if (_trayShowHideItem != null) _trayShowHideItem.Text = "РЎРєСЂС‹С‚СЊ РІРёРґР¶РµС‚";
        }

        private static void HideWidget()
        {
            if (_window != null && _window.IsVisible)
            {
                _window.Hide();
                if (_trayShowHideItem != null) _trayShowHideItem.Text = "РџРѕРєР°Р·Р°С‚СЊ РІРёРґР¶РµС‚";
            }
        }

        private static Window BuildWindow()
        {
            var win = new Window
            {
                Title = "Lord of the traffic Widget",
                Width = 104,
                Height = 118,
                WindowStartupLocation = WindowStartupLocation.Manual,
                WindowStyle = WindowStyle.None,
                AllowsTransparency = true,
                Background = Brushes.Transparent,
                ResizeMode = ResizeMode.NoResize,
                ShowInTaskbar = false,
                Topmost = true
            };

            PlaceTopRight(win);
            win.Loaded += (s, e) => PlaceTopRight(win);

            _card = new Border
            {
                Width = 88,
                Height = 102,
                CornerRadius = new CornerRadius(22),
                Background = new SolidColorBrush(Color.FromArgb(228, 15, 17, 24)),
                BorderThickness = new Thickness(1.2),
                BorderBrush = new SolidColorBrush(Color.FromArgb(90, 212, 175, 55)),
                Cursor = Cursors.Hand,
                Effect = new DropShadowEffect
                {
                    Color = Colors.Black,
                    BlurRadius = 16,
                    ShadowDepth = 4,
                    Opacity = 0.55
                }
            };

            var rootGrid = new Grid();

            var stack = new StackPanel
            {
                VerticalAlignment = VerticalAlignment.Center,
                HorizontalAlignment = HorizontalAlignment.Center
            };

            var btnGrid = new Grid
            {
                Width = 64,
                Height = 64,
                HorizontalAlignment = HorizontalAlignment.Center
            };

            _ringGlow = new DropShadowEffect
            {
                Color = Color.FromRgb(16, 185, 129),
                BlurRadius = 18,
                ShadowDepth = 0,
                Opacity = 0.75
            };

            _outerRing = new Ellipse
            {
                Width = 62,
                Height = 62,
                StrokeThickness = 3.5,
                Fill = Brushes.Transparent,
                Effect = _ringGlow
            };

            _innerCircle = new Ellipse
            {
                Width = 54,
                Height = 54
            };

            var powerCanvas = new Canvas
            {
                Width = 28,
                Height = 28,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center
            };

            _powerArc = new System.Windows.Shapes.Path
            {
                Data = Geometry.Parse("M 8.2,7.2 A 9.5,9.5 0 1 0 19.8,7.2"),
                StrokeThickness = 2.8,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round
            };

            _powerLine = new Line
            {
                X1 = 14,
                Y1 = 3.5,
                X2 = 14,
                Y2 = 13.0,
                StrokeThickness = 2.8,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round
            };

            powerCanvas.Children.Add(_powerArc);
            powerCanvas.Children.Add(_powerLine);

            btnGrid.Children.Add(_outerRing);
            btnGrid.Children.Add(_innerCircle);
            btnGrid.Children.Add(powerCanvas);

            var statusRow = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 7, 0, 0)
            };

            _statusDot = new Ellipse
            {
                Width = 6,
                Height = 6,
                Margin = new Thickness(0, 0, 5, 0),
                VerticalAlignment = VerticalAlignment.Center
            };

            _statusText = new TextBlock
            {
                FontFamily = new FontFamily("Segoe UI"),
                FontSize = 10.5,
                FontWeight = FontWeights.Bold,
                VerticalAlignment = VerticalAlignment.Center
            };

            statusRow.Children.Add(_statusDot);
            statusRow.Children.Add(_statusText);

            stack.Children.Add(btnGrid);
            stack.Children.Add(statusRow);

            // Subtle hide button (top-right corner, visible on hover)
            _hideBtn = new Border
            {
                Width = 18,
                Height = 18,
                CornerRadius = new CornerRadius(9),
                Background = new SolidColorBrush(Color.FromArgb(190, 38, 42, 58)),
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(0, 4, 4, 0),
                Opacity = 0,
                Cursor = Cursors.Hand,
                Child = new TextBlock
                {
                    Text = "вЂ”",
                    Foreground = Brushes.White,
                    FontSize = 10,
                    FontWeight = FontWeights.Bold,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                    Margin = new Thickness(0, -1, 0, 0)
                }
            };
            _hideBtn.MouseLeftButtonDown += (s, e) =>
            {
                e.Handled = true;
                HideWidget();
            };

            rootGrid.Children.Add(stack);
            rootGrid.Children.Add(_hideBtn);
            _card.Child = rootGrid;

            // Hover feedback
            _card.MouseEnter += (s, e) =>
            {
                _card.Background = new SolidColorBrush(Color.FromArgb(245, 22, 25, 36));
                _hideBtn.Opacity = 0.9;
            };
            _card.MouseLeave += (s, e) =>
            {
                _card.Background = new SolidColorBrush(Color.FromArgb(228, 15, 17, 24));
                _hideBtn.Opacity = 0;
            };

            // Click to toggle, drag to move
            _card.MouseLeftButtonDown += (s, e) =>
            {
                _isDragging = false;
                _mouseDownPos = win.PointToScreen(e.GetPosition(win));
                _windowStartPos = new Point(win.Left, win.Top);
                _card.CaptureMouse();
            };

            _card.MouseMove += (s, e) =>
            {
                if (!_card.IsMouseCaptured) return;
                var cur = win.PointToScreen(e.GetPosition(win));
                var dx = cur.X - _mouseDownPos.X;
                var dy = cur.Y - _mouseDownPos.Y;
                if (!_isDragging && (Math.Abs(dx) > 5 || Math.Abs(dy) > 5))
                {
                    _isDragging = true;
                }
                if (_isDragging)
                {
                    win.Left = _windowStartPos.X + dx;
                    win.Top = _windowStartPos.Y + dy;
                }
            };

            _card.MouseLeftButtonUp += (s, e) =>
            {
                if (_card.IsMouseCaptured) _card.ReleaseMouseCapture();
                if (!_isDragging)
                {
                    ToggleVpn();
                }
                _isDragging = false;
            };

            // Right-click menu
            var menu = new ContextMenu();
            var openItem = new MenuItem { Header = "РћС‚РєСЂС‹С‚СЊ Lord of the traffic" };
            openItem.Click += (s, e) => LaunchMainApp();

            _ctxTunItem = new MenuItem { Header = "Р РµР¶РёРј TUN (РІРµСЃСЊ РџРљ)", IsCheckable = true };
            _ctxTunItem.Click += (s, e) => ToggleTunMode();

            _ctxProxyItem = new MenuItem { Header = "РЎРёСЃС‚РµРјРЅС‹Р№ РїСЂРѕРєСЃРё", IsCheckable = true };
            _ctxProxyItem.Click += (s, e) => ToggleProxyMode();

            var hideItem = new MenuItem { Header = "РЎРєСЂС‹С‚СЊ РІРёРґР¶РµС‚ РІ С‚СЂРµР№" };
            hideItem.Click += (s, e) => HideWidget();

            var topmostItem = new MenuItem { Header = "РџРѕРІРµСЂС… РІСЃРµС… РѕРєРѕРЅ", IsCheckable = true, IsChecked = true };
            topmostItem.Click += (s, e) => { win.Topmost = topmostItem.IsChecked; };

            var resetPosItem = new MenuItem { Header = "Р’РµСЂРЅСѓС‚СЊ РІ РїСЂР°РІС‹Р№ РІРµСЂС…РЅРёР№ СѓРіРѕР»" };
            resetPosItem.Click += (s, e) => PlaceTopRight(win);

            var exitItem = new MenuItem { Header = "Р—Р°РєСЂС‹С‚СЊ РІРёРґР¶РµС‚" };
            exitItem.Click += (s, e) =>
            {
                DisposeTrayIcon();
                Application.Current.Shutdown();
            };

            menu.Items.Add(openItem);
            menu.Items.Add(new Separator());
            menu.Items.Add(_ctxTunItem);
            menu.Items.Add(_ctxProxyItem);
            menu.Items.Add(new Separator());
            menu.Items.Add(hideItem);
            menu.Items.Add(topmostItem);
            menu.Items.Add(resetPosItem);
            menu.Items.Add(new Separator());
            menu.Items.Add(exitItem);
            _card.ContextMenu = menu;

            win.Content = _card;
            return win;
        }

        private static void PlaceTopRight(Window win)
        {
            var area = SystemParameters.WorkArea;
            win.Left = area.Right - win.Width - 18;
            win.Top = area.Top + 38;
        }

        private static bool IsProxyEnabled()
        {
            try
            {
                using (var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Internet Settings", false))
                {
                    if (key == null) return false;
                    var enableObj = key.GetValue("ProxyEnable");
                    var server = key.GetValue("ProxyServer") as string ?? "";
                    int enabled = enableObj != null ? Convert.ToInt32(enableObj) : 0;
                    return enabled == 1 && server.IndexOf("7897", StringComparison.OrdinalIgnoreCase) >= 0;
                }
            }
            catch
            {
                return false;
            }
        }

        private static bool IsTunEnabled()
        {
            // First try live Mihomo HTTP API (fastest and most accurate)
            try
            {
                var req = (HttpWebRequest)WebRequest.Create(ControllerUrl);
                req.Method = "GET";
                req.Timeout = 250;
                req.ReadWriteTimeout = 250;
                req.Proxy = null;
                req.Headers["Authorization"] = "Bearer " + ControllerSecret;
                using (var resp = (HttpWebResponse)req.GetResponse())
                using (var reader = new StreamReader(resp.GetResponseStream()))
                {
                    var json = reader.ReadToEnd();
                    if (Regex.IsMatch(json, @"""tun""\s*:\s*\{[^}]*""enable""\s*:\s*true", RegexOptions.IgnoreCase))
                        return true;
                    if (Regex.IsMatch(json, @"""tun""\s*:\s*\{[^}]*""enable""\s*:\s*false", RegexOptions.IgnoreCase))
                        return false;
                }
            }
            catch { }

            // Fallback: read verge.yaml
            try
            {
                if (File.Exists(VergeYamlPath))
                {
                    var text = File.ReadAllText(VergeYamlPath);
                    return Regex.IsMatch(text, @"(?m)^enable_tun_mode:\s*true\s*$");
                }
            }
            catch { }

            return false;
        }

        private static bool IsMainAppRunning()
        {
            return Process.GetProcessesByName("Lord of the traffic").Length > 0;
        }

        private static void SendGlobalHotkey(byte key)
        {
            keybd_event(VK_CONTROL, 0, 0, UIntPtr.Zero);
            keybd_event(VK_MENU, 0, 0, UIntPtr.Zero);
            keybd_event(VK_SHIFT, 0, 0, UIntPtr.Zero);
            keybd_event(key, 0, 0, UIntPtr.Zero);
            Thread.Sleep(35);
            keybd_event(key, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
            keybd_event(VK_SHIFT, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
            keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
            keybd_event(VK_CONTROL, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
        }

        private static void SetSystemProxyFallback(bool enable)
        {
            using (var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Internet Settings", true))
            {
                if (key == null) return;
                key.SetValue("ProxyEnable", enable ? 1 : 0, RegistryValueKind.DWord);
                if (enable)
                {
                    key.SetValue("ProxyServer", ProxyAddr, RegistryValueKind.String);
                    var existingOverride = key.GetValue("ProxyOverride") as string;
                    if (string.IsNullOrWhiteSpace(existingOverride))
                    {
                        key.SetValue("ProxyOverride", DefaultBypass, RegistryValueKind.String);
                    }
                }
            }
            InternetSetOption(IntPtr.Zero, INTERNET_OPTION_SETTINGS_CHANGED, IntPtr.Zero, 0);
            InternetSetOption(IntPtr.Zero, INTERNET_OPTION_REFRESH, IntPtr.Zero, 0);
        }

        private static void LaunchMainApp()
        {
            try
            {
                if (File.Exists(MainExe))
                {
                    Process.Start(new ProcessStartInfo
                    {
                        FileName = MainExe,
                        WorkingDirectory = AppDir,
                        UseShellExecute = true
                    });
                }
            }
            catch { }
        }

        private static void ToggleTunMode()
        {
            _preferTun = true;
            if (IsMainAppRunning())
            {
                SendGlobalHotkey(VK_F10);
                Task.Delay(350).ContinueWith(_ => RefreshStateAsync());
            }
            else
            {
                LaunchMainApp();
            }
        }

        private static void ToggleProxyMode()
        {
            _preferTun = false;
            if (IsMainAppRunning())
            {
                SendGlobalHotkey(VK_F9);
                Task.Delay(300).ContinueWith(_ => RefreshStateAsync());
            }
            else
            {
                LaunchMainApp();
                SetSystemProxyFallback(!_isProxyOn);
                Task.Delay(300).ContinueWith(_ => RefreshStateAsync());
            }
        }

        private static void ToggleVpn()
        {
            if (!IsMainAppRunning())
            {
                LaunchMainApp();
                return;
            }

            if (_isOn)
            {
                // Turn off whatever is currently active
                if (_isTunOn)
                {
                    _preferTun = true;
                    SendGlobalHotkey(VK_F10);
                }
                if (_isProxyOn)
                {
                    if (!_isTunOn) _preferTun = false;
                    if (_isTunOn) Thread.Sleep(150);
                    SendGlobalHotkey(VK_F9);
                }
            }
            else
            {
                // Turn on preferred mode (last used mode, default Proxy)
                SendGlobalHotkey(_preferTun ? VK_F10 : VK_F9);
            }

            Task.Delay(350).ContinueWith(_ => RefreshStateAsync());
        }

        private static void StartPipeBridge()
        {
            var t = new Thread(() =>
            {
                while (true)
                {
                    try
                    {
                        string prodPipe = null;
                        foreach (var p in Directory.GetFiles(@"\\.\pipe\"))
                        {
                            var name = System.IO.Path.GetFileName(p);
                            if (name.StartsWith("verge-mihomo-production-", StringComparison.OrdinalIgnoreCase))
                            {
                                prodPipe = name;
                                break;
                            }
                        }
                        if (prodPipe == null)
                        {
                            Thread.Sleep(2000);
                            continue;
                        }

                        var hash = prodPipe.Substring("verge-mihomo-production-".Length);
                        var sidecarPipe = "verge-mihomo-sidecar-release-" + hash;

                        // Wait for client on sidecar pipe and proxy to production pipe
                        var server = new NamedPipeServerStream(
                            sidecarPipe,
                            PipeDirection.InOut,
                            NamedPipeServerStream.MaxAllowedServerInstances,
                            PipeTransmissionMode.Byte,
                            PipeOptions.Asynchronous
                        );
                        server.WaitForConnection();
                        var targetProd = prodPipe;
                        ThreadPool.QueueUserWorkItem(_ => ProxyPipeConnection(server, targetProd));
                    }
                    catch
                    {
                        Thread.Sleep(1500);
                    }
                }
            }) { IsBackground = true };
            t.Start();
        }

        private static void ProxyPipeConnection(NamedPipeServerStream server, string prodPipeName)
        {
            NamedPipeClientStream client = null;
            try
            {
                client = new NamedPipeClientStream(".", prodPipeName, PipeDirection.InOut, PipeOptions.Asynchronous);
                client.Connect(1500);

                var t1 = server.CopyToAsync(client);
                var t2 = client.CopyToAsync(server);
                Task.WhenAny(t1, t2).GetAwaiter().GetResult();
            }
            catch { }
            finally
            {
                try { server.Dispose(); } catch { }
                try { if (client != null) client.Dispose(); } catch { }
            }
        }

        private static void RefreshStateAsync()
        {
            if (_isRefreshing) return;
            _isRefreshing = true;

            Task.Run(() =>
            {
                bool tun = false;
                bool proxy = false;
                try
                {
                    tun = IsTunEnabled();
                    proxy = IsProxyEnabled();
                }
                catch { }
                finally
                {
                    _isRefreshing = false;
                }

                if (_window != null)
                {
                    _window.Dispatcher.BeginInvoke(new Action(() => ApplyVisualState(tun, proxy)));
                }
            });
        }

        private static void ApplyVisualState(bool tunOn, bool proxyOn)
        {
            _isTunOn = tunOn;
            _isProxyOn = proxyOn;
            _isOn = tunOn || proxyOn;

            if (tunOn) _preferTun = true;
            else if (proxyOn) _preferTun = false;

            if (_ctxTunItem != null) _ctxTunItem.IsChecked = tunOn;
            if (_ctxProxyItem != null) _ctxProxyItem.IsChecked = proxyOn;
            if (_trayTunItem != null) _trayTunItem.Checked = tunOn;
            if (_trayProxyItem != null) _trayProxyItem.Checked = proxyOn;

            if (_isOn)
            {
                var modeLabel = tunOn ? "TUN ON" : "PROXY ON";
                var modeDesc = (tunOn && proxyOn) ? "TUN + РџСЂРѕРєСЃРё" : (tunOn ? "TUN (РІРµСЃСЊ РџРљ)" : "РЎРёСЃС‚РµРјРЅС‹Р№ РїСЂРѕРєСЃРё");

                _outerRing.Stroke = new LinearGradientBrush(
                    Color.FromRgb(52, 211, 153),
                    Color.FromRgb(212, 175, 55),
                    45
                );
                _innerCircle.Fill = new RadialGradientBrush(
                    Color.FromRgb(16, 185, 129),
                    Color.FromRgb(5, 120, 87)
                );
                _ringGlow.Color = Color.FromRgb(16, 185, 129);
                _ringGlow.Opacity = 0.85;
                _powerArc.Stroke = Brushes.White;
                _powerLine.Stroke = Brushes.White;
                _statusDot.Fill = new SolidColorBrush(Color.FromRgb(52, 211, 153));
                _statusText.Foreground = new SolidColorBrush(Color.FromRgb(52, 211, 153));
                _statusText.Text = modeLabel;
                _card.BorderBrush = new SolidColorBrush(Color.FromArgb(140, 16, 185, 129));
                if (_trayIcon != null) _trayIcon.Text = "Lord of the traffic: " + modeLabel;
            }
            else
            {
                _outerRing.Stroke = new LinearGradientBrush(
                    Color.FromRgb(234, 198, 96),
                    Color.FromRgb(161, 122, 34),
                    45
                );
                _innerCircle.Fill = new RadialGradientBrush(
                    Color.FromRgb(30, 34, 48),
                    Color.FromRgb(18, 20, 29)
                );
                _ringGlow.Color = Color.FromRgb(212, 175, 55);
                _ringGlow.Opacity = 0.35;
                var goldBrush = new SolidColorBrush(Color.FromRgb(234, 198, 96));
                _powerArc.Stroke = goldBrush;
                _powerLine.Stroke = goldBrush;
                _statusDot.Fill = new SolidColorBrush(Color.FromRgb(148, 163, 184));
                _statusText.Foreground = new SolidColorBrush(Color.FromRgb(148, 163, 184));
                _statusText.Text = "VPN OFF";
                _card.BorderBrush = new SolidColorBrush(Color.FromArgb(90, 212, 175, 55));
                if (_trayIcon != null) _trayIcon.Text = "Lord of the traffic: VPN OFF";
            }
        }
    }
}

