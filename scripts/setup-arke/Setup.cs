// Standalone, current-user installer. Smooth owns installation, startup and removal.
using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media.Imaging;

[assembly: AssemblyTitle("Smooth U Arke 安装程序")]
[assembly: AssemblyProduct("Smooth U Arke")]
[assembly: AssemblyVersion(Release.Version + ".0")]
[assembly: AssemblyFileVersion(Release.Version + ".0")]

public static class Setup
{
    const string Product = "Smooth U Arke";
    static readonly string Folder = Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA"), "Programs", Product);
    static readonly string Target = Path.Combine(Folder, Product + ".exe");

    static Stream Resource(string name)
    {
        return typeof(Setup).Assembly.GetManifestResourceStream(name);
    }

    static bool Matches(string path)
    {
        using (var file = File.OpenRead(path))
        using (var hash = SHA256.Create())
            return BitConverter.ToString(hash.ComputeHash(file)).Replace("-", "") == Release.Digest;
    }

    // Keep the verified file open read-only until the native installer has exited.
    // Tests can inspect the launch request without executing a real installation.
    public static int WithPayload(Func<ProcessStartInfo, int> launch)
    {
        string dir = Path.Combine(Path.GetTempPath(), "SmoothUArke-" + Guid.NewGuid().ToString("N"));
        string path = Path.Combine(dir, Product + ".exe");
        Directory.CreateDirectory(dir);
        bool created = false;
        try
        {
            using (var input = new GZipStream(Resource("app.gz"), CompressionMode.Decompress))
            using (var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                created = true;
                input.CopyTo(output);
            }
            using (var guard = File.OpenRead(path))
            {
                if (!Matches(path)) throw new InvalidDataException("安装文件校验失败，请重新获取安装包。");
                // The portable copy can still be shutting down when the install
                // directory is new. Wait for it before starting the installed copy.
                foreach (var option in new [] { "--quit", "--install" }) {
                    var info = new ProcessStartInfo(path, option) {
                        UseShellExecute = false, WorkingDirectory = Environment.SystemDirectory
                    };
                    int code = launch(info);
                    if (code != 0) return code;
                }
                return 0;
            }
        }
        finally
        {
            try {
                if (created) File.Delete(path);
                Directory.Delete(dir, false);
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
    }

    static void Install()
    {
        int code = WithPayload(delegate(ProcessStartInfo info) {
            using (var installer = Process.Start(info))
            {
                installer.WaitForExit();
                return installer.ExitCode;
            }
        });
        if (code != 0 || !File.Exists(Target) || !Matches(Target))
            throw new IOException("安装未完成。请退出正在运行的 Smooth U Arke，检查安装目录后重试。");
    }

    public static Window CreateWindow()
    {
        Window window;
        using (var xaml = Resource("Setup.xaml")) window = (Window)XamlReader.Load(xaml);
        using (var ico = Resource("app.ico")) {
            var frames = new IconBitmapDecoder(ico, BitmapCreateOptions.PreservePixelFormat, BitmapCacheOption.OnLoad).Frames;
            window.Icon = frames.OrderByDescending(f => f.PixelWidth).First();
            ((Image)window.FindName("Logo")).Source = window.Icon;
        }
        ((TextBlock)window.FindName("Folder")).Text = Folder;
        ((TextBlock)window.FindName("VersionLabel")).Text = "版本 " + Release.Version + "   ·   Windows 11 x64";
        var status = (TextBlock)window.FindName("Status");
        var cancel = (Button)window.FindName("Cancel");
        var install = (Button)window.FindName("Install");
        bool busy = false;
        window.Closing += (s, e) => e.Cancel = busy;
        cancel.Click += (s, e) => window.Close();
        install.Click += async (s, e) => {
            if (busy) return;
            try {
                if (File.Exists(Target) && !Matches(Target)) {
                    MessageBox.Show(window, "安装目录中已有其他版本。请先备份并卸载原版本，再运行此安装包。", Product,
                        MessageBoxButton.OK, MessageBoxImage.Information);
                    return;
                }
                busy = true;
                cancel.IsEnabled = install.IsEnabled = false;
                status.Text = "正在校验并安装…";
                await Task.Run((Action)Install);
                busy = false;
                window.Close();
            }
            catch (Exception error) {
                busy = false;
                cancel.IsEnabled = install.IsEnabled = true;
                status.Text = "安装未完成";
                MessageBox.Show(window, error.Message, Product, MessageBoxButton.OK, MessageBoxImage.Error);
            }
        };
        return window;
    }

    [STAThread]
    public static int Main()
    {
        try {
            bool isFirst;
            using (var mutex = new Mutex(true, @"Local\SmoothUArkeSetup", out isFirst))
            {
                if (!isFirst) return 1;
                var app = new Application();
                return app.Run(CreateWindow());
            }
        }
        catch (Exception error) {
            MessageBox.Show(error.Message, Product, MessageBoxButton.OK, MessageBoxImage.Error);
            return 1;
        }
    }
}
