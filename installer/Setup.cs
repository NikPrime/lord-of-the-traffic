using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace LordOfTheTrafficSetup
{
    public class SetupApp
    {
        private static readonly string InstallDir = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "Lord of the traffic"
        );
        private static readonly string ConfigDir = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "io.github.clash-verge-rev.clash-verge-rev"
        );

        private static TextBlock _statusText;
        private static ProgressBar _progress;
        private static Button _installBtn;
        private static CheckBox _tunServiceCheck;
        private static CheckBox _desktopShortcutCheck;
        private static bool _installed;

        [STAThread]
        public static void Main()
        {
            var app = new Application();
            var win = BuildWindow();
            app.Run(win);
        }

        private static Window BuildWindow()
        {
            var win = new Window
            {
                Title = "Установка — Lord of the traffic",
                Width = 420,
                Height = 310,
                WindowStartupLocation = WindowStartupLocation.CenterScreen,
                ResizeMode = ResizeMode.NoResize,
                Background = new SolidColorBrush(Color.FromRgb(15, 17, 23)),
                Foreground = new SolidColorBrush(Color.FromRgb(226, 232, 240)),
                FontFamily = new FontFamily("Segoe UI")
            };

            var root = new StackPanel { Margin = new Thickness(26, 22, 26, 22) };

            var header = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 14) };
            var badge = new Border
            {
                Width = 40,
                Height = 40,
                CornerRadius = new CornerRadius(11),
                Background = new SolidColorBrush(Color.FromRgb(16, 185, 129)),
                Margin = new Thickness(0, 0, 12, 0),
                Child = new TextBlock
                {
                    Text = "⚡",
                    FontSize = 20,
                    Foreground = Brushes.White,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center
                }
            };
            var titleStack = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            titleStack.Children.Add(new TextBlock
            {
                Text = "Lord of the traffic",
                FontSize = 18,
                FontWeight = FontWeights.Bold,
                Foreground = Brushes.White
            });
            titleStack.Children.Add(new TextBlock
            {
                Text = "Native Rust + GPUI • v1.2.0",
                FontSize = 11.5,
                Foreground = new SolidColorBrush(Color.FromRgb(148, 163, 184))
            });
            header.Children.Add(badge);
            header.Children.Add(titleStack);
            root.Children.Add(header);

            _tunServiceCheck = new CheckBox
            {
                Content = "Установить службу для TUN (VPN на весь ПК)",
                IsChecked = true,
                Foreground = new SolidColorBrush(Color.FromRgb(226, 232, 240)),
                Margin = new Thickness(0, 4, 0, 8),
                FontSize = 12.5
            };
            _desktopShortcutCheck = new CheckBox
            {
                Content = "Создать ярлык на рабочем столе и в меню Пуск",
                IsChecked = true,
                Foreground = new SolidColorBrush(Color.FromRgb(226, 232, 240)),
                Margin = new Thickness(0, 0, 0, 16),
                FontSize = 12.5
            };
            root.Children.Add(_tunServiceCheck);
            root.Children.Add(_desktopShortcutCheck);

            _progress = new ProgressBar
            {
                Height = 8,
                Minimum = 0,
                Maximum = 100,
                Value = 0,
                Background = new SolidColorBrush(Color.FromRgb(30, 34, 48)),
                Foreground = new SolidColorBrush(Color.FromRgb(16, 185, 129)),
                BorderThickness = new Thickness(0),
                Margin = new Thickness(0, 0, 0, 8)
            };
            root.Children.Add(_progress);

            _statusText = new TextBlock
            {
                Text = "Готово к установке в %LOCALAPPDATA%\\Lord of the traffic",
                FontSize = 11.5,
                Foreground = new SolidColorBrush(Color.FromRgb(148, 163, 184)),
                TextTrimming = TextTrimming.CharacterEllipsis,
                Margin = new Thickness(0, 0, 0, 16)
            };
            root.Children.Add(_statusText);

            _installBtn = new Button
            {
                Content = "Установить",
                Height = 42,
                FontSize = 14,
                FontWeight = FontWeights.Bold,
                Foreground = Brushes.White,
                Background = new SolidColorBrush(Color.FromRgb(16, 185, 129)),
                BorderThickness = new Thickness(0),
                Cursor = System.Windows.Input.Cursors.Hand
            };
            _installBtn.Click += async (s, e) =>
            {
                if (_installed)
                {
                    LaunchInstalledApp();
                    win.Close();
                    return;
                }
                await RunInstallAsync(win);
            };
            root.Children.Add(_installBtn);

            win.Content = root;
            return win;
        }

        private static void SetStatus(Window win, string text, double pct)
        {
            win.Dispatcher.Invoke(() =>
            {
                _statusText.Text = text;
                _progress.Value = pct;
            });
        }

        private static async Task RunInstallAsync(Window win)
        {
            bool installTun = _tunServiceCheck.IsChecked == true;
            bool createShortcuts = _desktopShortcutCheck.IsChecked == true;

            _installBtn.IsEnabled = false;
            _tunServiceCheck.IsEnabled = false;
            _desktopShortcutCheck.IsEnabled = false;
            _installBtn.Content = "Установка...";

            try
            {
                await Task.Run(() =>
                {
                    SetStatus(win, "Останавливаю запущенные процессы...", 10);
                    foreach (var name in new[] { "Lord of the traffic", "LordOfTheTrafficWidget" })
                    {
                        foreach (var p in Process.GetProcessesByName(name))
                        {
                            try { p.Kill(); p.WaitForExit(1500); } catch { }
                        }
                    }

                    SetStatus(win, "Распаковываю файлы приложения...", 30);
                    Directory.CreateDirectory(InstallDir);
                    Directory.CreateDirectory(ConfigDir);

                    var asm = Assembly.GetExecutingAssembly();
                    using (var stream = asm.GetManifestResourceStream("payload.zip"))
                    {
                        if (stream == null) throw new Exception("Встроенный архив payload.zip не найден.");
                        using (var archive = new ZipArchive(stream, ZipArchiveMode.Read))
                        {
                            int total = archive.Entries.Count;
                            int done = 0;
                            foreach (var entry in archive.Entries)
                            {
                                if (string.IsNullOrEmpty(entry.Name)) continue;
                                var dest = Path.Combine(InstallDir, entry.FullName.Replace('/', Path.DirectorySeparatorChar));
                                Directory.CreateDirectory(Path.GetDirectoryName(dest));
                                using (var src = entry.Open())
                                using (var dst = File.Create(dest))
                                {
                                    src.CopyTo(dst);
                                }
                                done++;
                                SetStatus(win, "Распаковка: " + entry.Name, 30 + (40.0 * done / Math.Max(1, total)));
                            }
                        }
                    }

                    SetStatus(win, "Применяю оптимальные настройки TUN и DNS...", 75);
                    var cfgSrcDir = Path.Combine(InstallDir, "config");
                    CopyIfMissingOrSafe(Path.Combine(cfgSrcDir, "dns_config.yaml"), Path.Combine(ConfigDir, "dns_config.yaml"));
                    CopyIfMissingOrSafe(Path.Combine(cfgSrcDir, "tun_config.yaml"), Path.Combine(ConfigDir, "config.yaml"));

                    var resSrcDir = Path.Combine(InstallDir, "resources");
                    foreach (var geo in new[] { "geoip.dat", "geosite.dat", "Country.mmdb", "ASN.mmdb" })
                    {
                        CopyIfMissingOrSafe(Path.Combine(resSrcDir, geo), Path.Combine(ConfigDir, geo));
                    }

                    if (installTun)
                    {
                        var svcInst = Path.Combine(InstallDir, "resources", "clash-verge-service-install.exe");
                        if (File.Exists(svcInst))
                        {
                            SetStatus(win, "Устанавливаю службу TUN (подтвердите UAC)...", 85);
                            try
                            {
                                var psi = new ProcessStartInfo
                                {
                                    FileName = svcInst,
                                    WorkingDirectory = Path.GetDirectoryName(svcInst),
                                    UseShellExecute = true,
                                    Verb = "runas"
                                };
                                using (var p = Process.Start(psi))
                                {
                                    if (p != null) p.WaitForExit(15000);
                                }
                            }
                            catch { }
                        }
                    }

                    if (createShortcuts)
                    {
                        SetStatus(win, "Создаю ярлыки...", 95);
                        var exe = Path.Combine(InstallDir, "Lord of the traffic.exe");
                        var ico = Path.Combine(InstallDir, "lord-of-the-traffic.ico");
                        CreateShortcut(
                            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Lord of the traffic.lnk"),
                            exe, InstallDir, ico
                        );
                        CreateShortcut(
                            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Lord of the traffic.lnk"),
                            exe, InstallDir, ico
                        );
                    }

                    SetStatus(win, "Установка завершена!", 100);
                });

                _installed = true;
                _installBtn.Content = "Запустить Lord of the traffic";
                _installBtn.IsEnabled = true;
            }
            catch (Exception ex)
            {
                _statusText.Text = "Ошибка: " + ex.Message;
                _statusText.Foreground = new SolidColorBrush(Color.FromRgb(239, 68, 68));
                _installBtn.Content = "Повторить";
                _installBtn.IsEnabled = true;
            }
        }

        private static void CopyIfMissingOrSafe(string src, string dst)
        {
            if (File.Exists(src) && !File.Exists(dst))
            {
                File.Copy(src, dst, false);
            }
        }

        private static void CreateShortcut(string lnkPath, string target, string workDir, string icon)
        {
            try
            {
                var shellType = Type.GetTypeFromProgID("WScript.Shell");
                dynamic shell = Activator.CreateInstance(shellType);
                dynamic sc = shell.CreateShortcut(lnkPath);
                sc.TargetPath = target;
                sc.WorkingDirectory = workDir;
                if (File.Exists(icon)) sc.IconLocation = icon;
                sc.Description = "Lord of the traffic";
                sc.Save();
            }
            catch { }
        }

        private static void LaunchInstalledApp()
        {
            var exe = Path.Combine(InstallDir, "Lord of the traffic.exe");
            if (File.Exists(exe))
            {
                Process.Start(new ProcessStartInfo
                {
                    FileName = exe,
                    WorkingDirectory = InstallDir,
                    UseShellExecute = true
                });
            }
        }
    }
}
