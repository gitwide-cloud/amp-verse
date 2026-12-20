using System.Text.Json;
using System.Text.Json.Nodes;

namespace Amp.ServerManager;

/// <summary>
/// The server's place in Windows: Start menu and desktop shortcuts and the
/// per-user "start with Windows" entry. Preferences live beside the server's
/// private state in windows-integration.json, which the installed launcher
/// (launch-windows-installed.ps1 -Mode Integrate) also reads and writes. The
/// launcher creates shortcuts once; shortcuts the person deletes stay deleted.
/// </summary>
public static class WindowsIntegration
{
    /// <summary>Value name under HKCU\Software\Microsoft\Windows\CurrentVersion\Run.</summary>
    public const string RunValueName = "AMP Verse Server";
    public const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    public const string PreferenceFile = "windows-integration.json";
    public const string LauncherFile = "launch-windows-installed.ps1";

    public sealed record Preferences(bool StartWithWindows, bool ShortcutsCreated);

    /// <summary>The installed launcher beside amp-cast.exe, when this is a packaged installation.</summary>
    public static string? Launcher(ServerProfile profile)
    {
        var folder = Path.GetDirectoryName(profile.Executable);
        if (string.IsNullOrEmpty(folder)) return null;
        var launcher = Path.Combine(folder, LauncherFile);
        return File.Exists(launcher) ? launcher : null;
    }

    /// <summary>
    /// The command Windows runs at sign-in: the installed launcher in Tray
    /// mode, which starts this installation's server (never a second one) and
    /// shows the tray icon. Without the launcher, the manager's tray alone.
    /// </summary>
    public static string StartupCommand(ServerProfile profile, string managerExe, string profilePath, string windowsDirectory)
    {
        var launcher = Launcher(profile);
        if (launcher is null) return Quote(managerExe) + " --tray " + Quote(profilePath);
        var powershell = Path.Combine(windowsDirectory, "System32", "WindowsPowerShell", "v1.0", "powershell.exe");
        return Quote(powershell) + " -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File " + Quote(launcher) + " -Mode Tray";
    }

    public static string PreferencePath(ServerProfile profile) => Path.Combine(profile.ConfigDirectory, PreferenceFile);

    /// <summary>Saved preferences; a missing or unreadable file means the defaults (start with Windows on).</summary>
    public static Preferences Load(ServerProfile profile)
    {
        try {
            var node = JsonNode.Parse(File.ReadAllText(PreferencePath(profile)));
            if (node is JsonObject json && (int?)json["schema"] == 1)
                return new Preferences((bool?)json["start_with_windows"] ?? true, (bool?)json["shortcuts_created"] ?? false);
        } catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException or FormatException) { }
        return new Preferences(true, false);
    }

    /// <summary>Saves preferences, keeping any fields this version doesn't know.</summary>
    public static void Save(ServerProfile profile, Preferences preferences)
    {
        var path = PreferencePath(profile);
        JsonObject json;
        try { json = JsonNode.Parse(File.ReadAllText(path)) as JsonObject ?? new JsonObject(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException) { json = new JsonObject(); }
        json["schema"] = 1;
        json["start_with_windows"] = preferences.StartWithWindows;
        json["shortcuts_created"] = preferences.ShortcutsCreated;
        var temp = path + ".tmp";
        File.WriteAllText(temp, json.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        File.Move(temp, path, overwrite: true);
    }

    /// <summary>The server web page for a section such as "addons" (Server updates).</summary>
    public static string PageFor(ServerProfile profile, string section)
    {
        var builder = new UriBuilder(profile.WebUrl) { Fragment = section };
        return builder.Uri.AbsoluteUri;
    }

    static string Quote(string value) => "\"" + value + "\"";
}
