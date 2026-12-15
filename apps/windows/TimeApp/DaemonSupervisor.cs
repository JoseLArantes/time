using System.Diagnostics;

namespace TimeApp;

/// <summary>
/// Starts the bundled <c>time.exe</c> when the local API is down, and stops only that child.
/// </summary>
public sealed class DaemonSupervisor
{
    private Process? _child;

    public DaemonSupervisor()
    {
        var local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        DataDir = Path.Combine(local, "time");
    }

    public string DataDir { get; }

    public string? Token { get; private set; }

    public string? DaemonPath { get; private set; }

    public void ReadToken()
    {
        var path = Path.Combine(DataDir, "api_token");
        if (!File.Exists(path))
        {
            Token = null;
            return;
        }

        var text = File.ReadAllText(path).Trim();
        Token = text.Length == 0 ? null : text;
    }

    public async Task<bool> EnsureRunningAsync(TimeApiClient api)
    {
        if (await api.IsHealthyAsync())
        {
            ReadToken();
            return Token != null;
        }

        if (_child is { HasExited: false })
        {
            return await WaitForHealthAsync(api);
        }

        var exe = FindDaemon();
        DaemonPath = exe;
        if (exe == null)
        {
            return false;
        }

        var start = new ProcessStartInfo(exe)
        {
            UseShellExecute = false,
            CreateNoWindow = true,
            WorkingDirectory = Path.GetDirectoryName(exe) ?? DataDir,
        };
        start.ArgumentList.Add("--data-dir");
        start.ArgumentList.Add(DataDir);
        start.ArgumentList.Add("daemon");
        _child = Process.Start(start);
        if (_child == null)
        {
            return false;
        }

        return await WaitForHealthAsync(api);
    }

    public void StopIfOwned()
    {
        var child = _child;
        _child = null;
        if (child == null)
        {
            return;
        }

        try
        {
            if (!child.HasExited)
            {
                child.Kill(entireProcessTree: true);
            }
        }
        catch (InvalidOperationException)
        {
        }
        catch (System.ComponentModel.Win32Exception)
        {
        }
        finally
        {
            child.Dispose();
        }
    }

    private async Task<bool> WaitForHealthAsync(TimeApiClient api)
    {
        for (var attempt = 0; attempt < 20; attempt++)
        {
            await Task.Delay(150);
            if (await api.IsHealthyAsync())
            {
                ReadToken();
                return Token != null;
            }
        }

        return false;
    }

    private static string? FindDaemon()
    {
        var beside = Path.Combine(AppContext.BaseDirectory, "time.exe");
        if (File.Exists(beside))
        {
            return beside;
        }

        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        for (var depth = 0; depth < 8 && dir != null; depth++, dir = dir.Parent)
        {
            var release = Path.Combine(dir.FullName, "target", "release", "time.exe");
            var cross = Path.Combine(dir.FullName, "target", "x86_64-pc-windows-msvc", "release", "time.exe");
            if (File.Exists(release))
            {
                return release;
            }

            if (File.Exists(cross))
            {
                return cross;
            }
        }

        return null;
    }
}
