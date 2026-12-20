using Amp.ServerManager;
using System.Diagnostics;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;
using Microsoft.Win32;

internal sealed class ManagerContext : ApplicationContext
{
    private readonly string profilePath;
    private ServerProfile profile;
    private readonly NotifyIcon tray;
    private readonly System.Windows.Forms.Timer timer = new() { Interval = 5000 };
    private readonly ToolStripMenuItem status = new("Checking server…") { Enabled = false };
    private readonly Control windowDispatcher = new();
    private readonly RegisteredWaitHandle activationWait;
    private readonly Icon? appIcon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
    private Form? window;
    private WebView2? browser;
    private readonly ToolStripMenuItem startWithWindows = new("Start with Windows") { CheckOnClick = true };
    private static readonly HttpClient http = new() { Timeout = TimeSpan.FromSeconds(3) };
    private ServerStatus? live;
    private bool busy;

    public ManagerContext(string path, ServerProfile initial, bool open, EventWaitHandle activation)
    {
        profilePath = path;
        profile = initial;
        var menu = new ContextMenuStrip();
        menu.Items.Add(status);
        var openItem = new ToolStripMenuItem("Open AMP Verse Server", null, (_, _) => OpenWindow());
        openItem.Font = new Font(openItem.Font, FontStyle.Bold);
        menu.Items.Add(openItem);
        menu.Items.Add("Check for updates…", null, (_, _) => OpenWindow("addons"));
        menu.Items.Add("Open in browser", null, (_, _) => OpenBrowser());
        menu.Items.Add(new ToolStripSeparator());
        startWithWindows.Checked = StartupRegistered();
        startWithWindows.CheckedChanged += (_, _) => SetStartWithWindows(startWithWindows.Checked);
        menu.Items.Add(startWithWindows);
        menu.Items.Add("Start the server", null, (_, _) => Start());
        menu.Items.Add("Stop the server", null, async (_, _) => await StopServer(restart: false));
        menu.Items.Add("Restart the server", null, async (_, _) => await StopServer(restart: true));
        menu.Items.Add("Manager settings…", null, (_, _) => Settings());
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Exit tray (server keeps running)", null, (_, _) => ExitThread());
        tray = new NotifyIcon { Icon = appIcon ?? SystemIcons.Application, Text = "AMP Verse Server", ContextMenuStrip = menu, Visible = true };
        tray.DoubleClick += (_, _) => OpenWindow();
        tray.MouseClick += (_, e) => { if (e.Button == MouseButtons.Left) OpenWindow(); };
        _ = windowDispatcher.Handle;
        activationWait = ThreadPool.RegisterWaitForSingleObject(activation, (_, _) => {
            try { windowDispatcher.BeginInvoke(new Action(OpenWindow)); }
            catch (InvalidOperationException) { }
        }, null, Timeout.Infinite, executeOnlyOnce: false);
        timer.Tick += (_, _) => RefreshStatus();
        timer.Start();
        RefreshStatus();
        if (open) OpenWindow();
    }
    private async void RefreshStatus()
    {
        if (busy) return;
        try { status.Text = new ServerController(profile, new ProcessHost()).Inspect().State; }
        catch (Exception e) { status.Text = "Cannot inspect server: " + e.Message; }
        live = await ReadStatus();
        if (live is not null) status.Text = live.Line();
        // Tray tooltips are limited to 127 characters.
        var tip = "AMP Verse Server · " + status.Text;
        tray.Text = tip.Length > 127 ? tip[..127] : tip;
    }
    private async Task<ServerStatus?> ReadStatus()
    {
        try {
            var origin = new Uri(profile.WebUrl).GetLeftPart(UriPartial.Authority);
            return ServerStatus.Parse(await http.GetStringAsync(origin + "/api/status"));
        } catch (Exception e) when (e is HttpRequestException or TaskCanceledException or UriFormatException) { return null; }
    }
    /// <summary>Graceful stop through the server (playback ends cleanly); Restart then starts it again.</summary>
    private async Task StopServer(bool restart)
    {
        if (busy) return;
        var current = await ReadStatus();
        if (current is null) {
            if (restart) { Start(); return; }
            MessageBox.Show("The server isn't answering on " + profile.WebUrl + ". If it's running, close it from the server PC's console.", "AMP Verse Server");
            return;
        }
        if (current.Updating) {
            MessageBox.Show("An update is in progress. The server restarts by itself when it finishes.", "AMP Verse Server");
            return;
        }
        if (current.Playing && MessageBox.Show(
                "Music is playing on this server" + (current.Listeners > 0 ? $" to {current.Listeners} listener{(current.Listeners == 1 ? "" : "s")}" : "") +
                ". " + (restart ? "Restarting" : "Stopping") + " ends it. Continue?",
                "AMP Verse Server", MessageBoxButtons.YesNo, MessageBoxIcon.Warning) != DialogResult.Yes) return;
        busy = true;
        status.Text = restart ? "Restarting the server…" : "Stopping the server…";
        try {
            var origin = new Uri(profile.WebUrl).GetLeftPart(UriPartial.Authority);
            using var request = new HttpRequestMessage(HttpMethod.Post, origin + "/api/server/stop");
            request.Headers.Add("x-amp-manager", "stop");
            using var reply = await http.SendAsync(request);
            if (!reply.IsSuccessStatusCode) throw new InvalidOperationException("The server refused to stop (" + (int)reply.StatusCode + ").");
            // Wait for this installation's process to exit before starting again.
            var deadline = DateTime.UtcNow.AddSeconds(30);
            while (DateTime.UtcNow < deadline && !new ServerController(profile, new ProcessHost()).Inspect().CanStart) await Task.Delay(500);
            busy = false;
            if (restart) Start();
        } catch (Exception e) {
            busy = false;
            MessageBox.Show(e.Message, restart ? "Server not restarted" : "Server not stopped", MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
        RefreshStatus();
    }
    private bool StartupRegistered()
    {
        try {
            using var run = Registry.CurrentUser.OpenSubKey(WindowsIntegration.RunKey);
            return run?.GetValue(WindowsIntegration.RunValueName) is string;
        } catch (Exception) { return false; }
    }
    /// <summary>Adds or removes the per-user sign-in entry and remembers the choice for the launcher.</summary>
    private void SetStartWithWindows(bool on)
    {
        try {
            using var run = Registry.CurrentUser.CreateSubKey(WindowsIntegration.RunKey, writable: true);
            if (on) run.SetValue(WindowsIntegration.RunValueName, WindowsIntegration.StartupCommand(profile, Application.ExecutablePath, profilePath, Environment.GetFolderPath(Environment.SpecialFolder.Windows)));
            else run.DeleteValue(WindowsIntegration.RunValueName, throwOnMissingValue: false);
            var saved = WindowsIntegration.Load(profile);
            WindowsIntegration.Save(profile, saved with { StartWithWindows = on });
            tray.ShowBalloonTip(4000, "AMP Verse Server", on ? "The server and this tray icon start when you sign in to Windows." : "The server no longer starts when you sign in. Use the Start menu shortcut to open it.", ToolTipIcon.Info);
        } catch (Exception e) {
            MessageBox.Show(e.Message, "Start with Windows not changed");
            startWithWindows.Checked = StartupRegistered();
        }
    }
    private void Start()
    {
        try {
            var pid = new ServerController(profile, new ProcessHost()).Start();
            MessageBox.Show($"Started PID {pid}. Check the server window for readiness. Closing this manager will not stop it.", "AMP Verse Server");
        } catch (Exception e) { MessageBox.Show(e.Message, "Server not started", MessageBoxButtons.OK, MessageBoxIcon.Warning); }
        RefreshStatus();
    }
    private void Settings()
    {
        using var editor = new SettingsForm(profile);
        if (editor.ShowDialog() != DialogResult.OK) return;
        try {
            var updated = editor.Profile;
            if (updated.Identity != profile.Identity)
                throw new InvalidOperationException("To manage another installation, exit this manager and select its profile. The running server was not changed.");
            updated.Save(profilePath);
            profile = updated;
            window?.Close();
            RefreshStatus();
        } catch (Exception e) { MessageBox.Show(e.Message, "Settings not saved"); }
    }
    private void OpenBrowser()
    {
        try { Process.Start(new ProcessStartInfo(profile.WebUrl) { UseShellExecute = true })?.Dispose(); }
        catch (Exception e) { MessageBox.Show(e.Message, "Could not open the server in your browser"); }
    }
    private void OpenWindow() => OpenWindow(null);
    /// <summary>Opens (or brings forward) the server window, optionally at a section such as "addons".</summary>
    private async void OpenWindow(string? section)
    {
        if (window is not null) {
            if (window.WindowState == FormWindowState.Minimized) window.WindowState = FormWindowState.Normal;
            window.Show();
            window.Activate();
            if (section is not null && browser?.CoreWebView2 is { } open)
                open.Navigate(StudioUri(section));
            return;
        }
        var form = new Form { Text = "AMP Verse Server — server playback continues after closing", Width = 1150, Height = 800, MinimumSize = new Size(640, 480), ShowInTaskbar = true, Icon = appIcon ?? SystemIcons.Application };
        var view = new WebView2 { Dock = DockStyle.Fill };
        browser = view;
        form.Controls.Add(view);
        window = form;
        form.FormClosed += (_, _) => { window = null; browser = null; view.Dispose(); };
        form.Show();
        try {
            var data = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "AMPVerse", "ServerManager", profile.Identity, "WebView");
            var environment = await CoreWebView2Environment.CreateAsync(null, data);
            if (form.IsDisposed) return;
            await view.EnsureCoreWebView2Async(environment);
            if (form.IsDisposed) return;
            var origin = new Uri(profile.WebUrl);
            view.CoreWebView2.Settings.AreDevToolsEnabled = false;
            view.CoreWebView2.Settings.AreHostObjectsAllowed = false;
            view.CoreWebView2.Settings.IsWebMessageEnabled = false;
            view.CoreWebView2.NavigationStarting += (_, e) => {
                if (!Uri.TryCreate(e.Uri, UriKind.Absolute, out var target) || target.GetLeftPart(UriPartial.Authority) != origin.GetLeftPart(UriPartial.Authority)) e.Cancel = true;
            };
            view.CoreWebView2.NewWindowRequested += (_, e) => e.Handled = true;
            view.CoreWebView2.PermissionRequested += (_, e) => e.State = CoreWebView2PermissionState.Deny;
            view.CoreWebView2.Navigate(StudioUri(section));
        } catch (Exception e) {
            if (!form.IsDisposed) {
                view.Dispose();
                form.Controls.Add(new Label { Dock = DockStyle.Fill, Padding = new Padding(24), Text = "The embedded server window could not open. Check that Microsoft Edge WebView2 Runtime is installed. The server is unchanged and remains accessible in your browser.\n\n" + e.Message });
                if (MessageBox.Show("This PC can't show the server window (Microsoft Edge WebView2 is missing). Open the server in your web browser instead?", "AMP Verse Server", MessageBoxButtons.YesNo) == DialogResult.Yes)
                    OpenBrowser();
            }
        }
    }
    /// <summary>The server's studio page with server speakers selected, at an optional section.</summary>
    private string StudioUri(string? section)
    {
        var origin = new Uri(section is null ? profile.WebUrl : WindowsIntegration.PageFor(profile, section));
        var studio = new UriBuilder(origin) {
            Query = string.Join("&", new[] { "amp_output=server", origin.Query.TrimStart('?') }
                .Where(value => value.Length != 0))
        };
        return studio.Uri.AbsoluteUri;
    }
    protected override void ExitThreadCore()
    {
        timer.Stop();
        window?.Close();
        tray.Visible = false;
        base.ExitThreadCore();
    }
    protected override void Dispose(bool disposing)
    {
        if (disposing) {
            activationWait.Unregister(null);
            windowDispatcher.Dispose();
            timer.Dispose();
            tray.Dispose();
            window?.Dispose();
            appIcon?.Dispose();
        }
        base.Dispose(disposing);
    }
}

internal sealed class SettingsForm : Form
{
    private readonly TextBox[] fields;
    private readonly CheckBox useInstalledLauncher = new() { Text = "Use the existing Windows server launcher", AutoSize = true };
    public ServerProfile Profile => new(fields[0].Text, fields[1].Text, fields[2].Text, fields[3].Text,
        fields[4].Text, fields[5].Text, useInstalledLauncher.Checked, fields[6].Text.Trim());
    public SettingsForm(ServerProfile profile)
    {
        Text = "Manager settings — existing server configuration is preserved";
        Width = 760; Height = 440;
        var panel = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 2, RowCount = 10, Padding = new Padding(12), AutoScroll = true };
        panel.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 170));
        panel.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        fields = new[] { profile.Executable, profile.MusicDirectory, profile.ConfigDirectory, profile.DeviceDirectory,
            profile.Bind, profile.WebUrl, profile.ServerName ?? Environment.MachineName }
            .Select(v => new TextBox { Text = v, Dock = DockStyle.Fill }).ToArray();
        var names = new[] { "Installed executable", "Existing music folder", "Server config directory",
            "Device identity directory", "Listen IP:port", "Local server web URL", "Server name" };
        for (var i = 0; i < fields.Length; i++) { panel.Controls.Add(new Label { Text = names[i], AutoSize = true }, 0, i); panel.Controls.Add(fields[i], 1, i); }
        var note = new Label { Text = "These preferences affect only a future explicit Start. Saving never restarts the server, edits server.json, changes the firewall or stops playback.", AutoSize = true, MaximumSize = new Size(690, 0) };
        useInstalledLauncher.Checked = profile.UseInstalledLauncher;
        panel.Controls.Add(useInstalledLauncher, 1, fields.Length);
        panel.Controls.Add(note, 0, fields.Length + 1); panel.SetColumnSpan(note, 2);
        var save = new Button { Text = "Save preferences", AutoSize = true, DialogResult = DialogResult.OK };
        panel.Controls.Add(save, 1, fields.Length + 2);
        Controls.Add(panel); AcceptButton = save;
    }
}
