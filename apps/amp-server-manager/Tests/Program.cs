using Amp.ServerManager;
using System.Diagnostics;

// A disposable real-process fixture, never an installed server.
if (args.Length == 1 && Directory.Exists(args[0]) && File.Exists(Path.Combine(args[0], "fixture-child"))) {
    var pending = Path.Combine(args[0], "child.pid.pending");
    File.WriteAllText(pending, Environment.ProcessId.ToString());
    File.Move(pending, Path.Combine(args[0], "child.pid"));
    var deadline = DateTime.UtcNow.AddSeconds(30);
    while (!File.Exists(Path.Combine(args[0], "stop-child")) && DateTime.UtcNow < deadline) Thread.Sleep(50);
    return;
}
if (args.Length == 2 && args[0] == "--fixture-launcher") {
    var fixtureProfile = ServerProfile.Load(args[1]);
    new ServerController(fixtureProfile, new FixtureProcessHost(fixtureProfile.Executable)).Start();
    return;
}

var root = Path.Combine(Path.GetTempPath(), "amp-manager-test-" + Guid.NewGuid());
Directory.CreateDirectory(root);
try {
    var exe = Path.Combine(root, OperatingSystem.IsWindows() ? "amp-cast.exe" : "amp-cast");
    File.WriteAllText(exe, "synthetic, never executed");
    File.WriteAllText(Path.Combine(root, "server.json"), "existing config");
    File.WriteAllText(Path.Combine(root, "device.json"), "existing identity");
    var profile = new ServerProfile(exe, root, root, root, "127.0.0.1:8787", "http://127.0.0.1:8787/#cast");
    var host = new FakeHost();
    var controller = new ServerController(profile, host);
    Check(controller.Inspect().CanStart, "empty host can start");
    Check(controller.Start() == 123 && host.Starts == 1, "explicit start exactly once");
    Check(host.Info!.ArgumentList.Single() == root, "music argument is not shell expanded");
    Check(host.Info.Environment["AMP_CAST_CONFIG_DIR"] == root && host.Info.Environment["AMP_DEVICE_CONFIG_DIR"] == root, "original config/identity paths passed");
    Check(!host.Info.UseShellExecute && !host.Info.RedirectStandardOutput, "independent child, no shell or parent output pipe");
    var namedProfile = profile with { ServerName = "Room audio" };
    Check(namedProfile.StartInfo().Environment["AMP_CAST_SERVER_NAME"] == "Room audio" &&
        namedProfile.Identity == profile.Identity, "server name reaches the child without changing its identity");
    Reject(() => (profile with { ServerName = " " }).Validate(false), "blank server name refused");
    host.Servers = [new(123, exe)];
    Check(!controller.Inspect().CanStart, "existing server detected");
    Reject(() => controller.Start(), "duplicate start");
    host.Servers = [new(456, null)];
    Reject(() => controller.Start(), "inaccessible process fails closed");
    host.Servers = [new(456, Path.Combine(root, "other", Path.GetFileName(exe)))];
    Reject(() => controller.Start(), "different installation not duplicated");
    host.Servers = [new(123, exe), new(456, exe)];
    Reject(() => controller.Start(), "multiple instances not adopted");
    Check(host.Starts == 1, "all refused starts leave process untouched");
    Reject(() => (profile with { WebUrl = "http://example.com/" }).Validate(false), "remote URL refused");
    Reject(() => (profile with { WebUrl = "http://user:secret@127.0.0.1:8787/" }).Validate(false), "embedded credentials refused");
    Reject(() => (profile with { Bind = "127.0.0.1:8788" }).StartInfo(), "mismatched port refused");
    Reject(() => (profile with { ConfigDirectory = Path.Combine(root, "absent") }).StartInfo(), "no new server identity directory");
    if (OperatingSystem.IsWindows()) {
        var launcher = Path.Combine(root, "Start AMP Verse Server.ps1");
        File.WriteAllText(launcher, "synthetic, never executed");
        var launchProfile = namedProfile with { UseInstalledLauncher = true };
        var launchHost = new FakeHost { LauncherServer = new ServerProcess(456, exe) };
        Check(new ServerController(launchProfile, launchHost).Start() == 456 && launchHost.Starts == 0,
            "existing launcher owns startup and returns the actual server PID");
        Check(launchHost.Info!.ArgumentList.Last() == launcher &&
            launchHost.Info.ArgumentList.Contains("-NonInteractive"), "exact existing script is invoked headlessly");
        Check(launchHost.Info.Environment["AMP_CAST_SERVER_NAME"] == "Room audio", "installed launcher inherits the name");
    }
    var settings = Path.Combine(root, "manager.json");
    var state = Path.Combine(root, "server.json");
    File.WriteAllText(state, "existing profile sentinel");
    namedProfile.Save(settings);
    Check(ServerProfile.Load(settings) == namedProfile, "manager preferences and server name round trip");
    if (OperatingSystem.IsWindows() && args.Length == 2 && args[0] == "--manager-exe") {
        var name = "Local\\AMPVerseManager-" + profile.Identity;
        using var activation = new EventWaitHandle(false, EventResetMode.AutoReset, name + "-Open");
        using var existingManager = new Mutex(true, name, out var created);
        Check(created, "isolated manager fixture owns its instance name");
        try {
            var open = new ProcessStartInfo(Path.GetFullPath(args[1])) { UseShellExecute = false, CreateNoWindow = true };
            open.ArgumentList.Add("--window");
            open.ArgumentList.Add(settings);
            using var second = Process.Start(open)!;
            Check(second.WaitForExit(10000) && second.ExitCode == 0, "second launch exits successfully");
            Check(activation.WaitOne(1000), "second launch signals the running manager to open its window");
        } finally { existingManager.ReleaseMutex(); }
    }
    Check(File.ReadAllText(state) == "existing profile sentinel", "server config untouched");
    // Windows integration preferences: default on, round trip, unknown fields kept.
    Check(WindowsIntegration.Load(profile) == new WindowsIntegration.Preferences(true, false), "start with Windows defaults on");
    File.WriteAllText(WindowsIntegration.PreferencePath(profile), "{\"schema\":1,\"start_with_windows\":true,\"shortcuts_created\":true,\"later\":7}");
    WindowsIntegration.Save(profile, new WindowsIntegration.Preferences(false, true));
    Check(WindowsIntegration.Load(profile) == new WindowsIntegration.Preferences(false, true), "turning startup off is kept");
    Check(File.ReadAllText(WindowsIntegration.PreferencePath(profile)).Contains("\"later\""), "unknown preference fields survive a save");
    File.WriteAllText(WindowsIntegration.PreferencePath(profile), "not json");
    Check(WindowsIntegration.Load(profile).StartWithWindows, "unreadable preferences fall back to the default");
    File.Delete(WindowsIntegration.PreferencePath(profile));
    Check(WindowsIntegration.StartupCommand(profile, "C:\\M\\amp-server-manager.exe", "C:\\P\\manager.json", "C:\\Windows")
        == "\"C:\\M\\amp-server-manager.exe\" --tray \"C:\\P\\manager.json\"", "without the installed launcher, sign-in opens the tray only");
    var installedLauncher = Path.Combine(root, WindowsIntegration.LauncherFile);
    File.WriteAllText(installedLauncher, "synthetic, never executed");
    var startup = WindowsIntegration.StartupCommand(profile, "manager.exe", "profile.json", "C:\\Windows");
    Check(startup.Contains("-WindowStyle Hidden") && startup.EndsWith("\"" + installedLauncher + "\" -Mode Tray"), "sign-in starts this installation through its launcher in Tray mode");
    File.Delete(installedLauncher);
    Check(WindowsIntegration.PageFor(profile, "addons") == "http://127.0.0.1:8787/#addons", "Check for updates opens the server updates page");
    var playing = ServerStatus.Parse("{\"build\":{\"version\":\"1.1.0-rc.62\"},\"server_output\":true,\"listeners\":2,\"update\":{\"busy\":true,\"status\":\"Downloading 1.1.0-rc.63…\"}}")!;
    Check(playing.Playing && playing.Line() == "Running · v1.1.0-rc.62 · playing to 2 listeners · Downloading 1.1.0-rc.63…", "tray shows version, playback and update progress");
    Check(!ServerStatus.Parse("{\"build\":{\"version\":\"1\"},\"listeners\":0}")!.Playing, "idle server is not playing");
    Check(ServerStatus.Parse("not json") is null, "unreadable status is ignored");
    // Manager launcher exits, while a genuine child keeps running. No network or music.
    var sourceDirectory = AppContext.BaseDirectory;
    foreach (var file in Directory.GetFiles(sourceDirectory)) File.Copy(file, Path.Combine(root, Path.GetFileName(file)), true);
    var appHost = Path.Combine(sourceDirectory, OperatingSystem.IsWindows() ? "Tests.exe" : "Tests");
    File.Copy(appHost, exe, true);
    File.WriteAllText(Path.Combine(root, "fixture-child"), "synthetic");
    profile.Save(settings);
    var launcherInfo = new ProcessStartInfo(appHost) { UseShellExecute = false };
    launcherInfo.ArgumentList.Add("--fixture-launcher"); launcherInfo.ArgumentList.Add(settings);
    using (var launcher = Process.Start(launcherInfo)!) {
        Check(launcher.WaitForExit(10000) && launcher.ExitCode == 0, "fixture manager exits normally");
    }
    var pidPath = Path.Combine(root, "child.pid");
    var until = DateTime.UtcNow.AddSeconds(10);
    var childPid = 0;
    while (childPid <= 0 && DateTime.UtcNow < until) {
        try {
            using var stream = File.Open(pidPath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            using var reader = new StreamReader(stream);
            int.TryParse(reader.ReadToEnd(), out childPid);
        } catch (IOException) {
            // On a network share, a reader may briefly race the published file.
        }
        if (childPid <= 0) Thread.Sleep(50);
    }
    Check(childPid > 0, "independent child ready after manager exit");
    using (var child = Process.GetProcessById(childPid)) {
        try {
            Thread.Sleep(200);
            Check(!child.HasExited, "child survives manager exit");
            Check(new ProcessHost().FindServers().Any(p => p.Id == child.Id), "real process detection finds fixture");
        } finally {
            File.WriteAllText(Path.Combine(root, "stop-child"), "stop disposable fixture only");
            Check(child.WaitForExit(10000), "fixture child exits cleanly");
        }
    }
    Console.WriteLine("PASS: process ownership, fail-closed detection, launch isolation, path/profile preservation and settings persistence.");
} finally { Directory.Delete(root, true); }

static void Check(bool value, string name) { if (!value) throw new Exception(name); }
static void Reject(Action action, string name) {
    try { action(); } catch (Exception e) when (e is InvalidOperationException or InvalidDataException) { return; }
    throw new Exception("Expected refusal: " + name);
}
sealed class FakeHost : IProcessHost {
    public IReadOnlyList<ServerProcess> Servers = [];
    public int Starts;
    public ServerProcess? LauncherServer;
    public ProcessStartInfo? Info;
    public IReadOnlyList<ServerProcess> FindServers() => Servers;
    public int Start(ProcessStartInfo info) { Info = info; Starts++; return 123; }
    public void RunLauncher(ProcessStartInfo info) {
        Info = info;
        if (LauncherServer is { } server) Servers = [server];
    }
}

// Filter ONLY our disposable fixture. Production ProcessHost remains conservative
// about every amp-cast process; a real server on the test host is never touched.
sealed class FixtureProcessHost(string executable) : IProcessHost {
    public IReadOnlyList<ServerProcess> FindServers() => new ProcessHost().FindServers().Where(p => p.Executable == executable).ToArray();
    public int Start(ProcessStartInfo info) => new ProcessHost().Start(info);
    public void RunLauncher(ProcessStartInfo info) => new ProcessHost().RunLauncher(info);
}
