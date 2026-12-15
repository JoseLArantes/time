namespace TimeApp;

/// <summary>
/// Writes <c>Startup\TimeApp.cmd</c>. The daemon keeps its own <c>Time.cmd</c>.
/// </summary>
public static class LoginStartup
{
    public static string CommandPath =>
        Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.Startup),
            "TimeApp.cmd");

    public static bool IsInstalled => File.Exists(CommandPath);

    public static void Install()
    {
        var exe = Environment.ProcessPath
            ?? throw new InvalidOperationException("TimeApp.exe path is unavailable.");
        var directory = Path.GetDirectoryName(CommandPath);
        if (!string.IsNullOrEmpty(directory))
        {
            Directory.CreateDirectory(directory);
        }

        var quoted = exe.Replace("\"", "\"\"", StringComparison.Ordinal);
        File.WriteAllText(CommandPath, "@echo off\r\nstart \"\" \"" + quoted + "\"\r\n");
    }

    public static void Uninstall()
    {
        if (File.Exists(CommandPath))
        {
            File.Delete(CommandPath);
        }
    }
}
