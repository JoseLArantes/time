using System.Runtime.InteropServices;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.UI;

namespace TimeApp;

public sealed partial class FlyoutWindow : Window
{
    private const int FlyoutWidth = 340;
    private const int FlyoutHeight = 520;
    private const uint SpiGetWorkArea = 0x0030;

    private readonly DaemonSupervisor _daemon;
    private readonly TimeApiClient _api = new();
    private readonly DispatcherTimer _timer;
    private readonly SolidColorBrush _emerald = Brush(0x34, 0xD3, 0x99);
    private readonly SolidColorBrush _gold = Brush(0xE8, 0xB8, 0x6D);
    private readonly SolidColorBrush _coral = Brush(0xE0, 0x6C, 0x75);

    private bool _visible;
    private bool _allowClose;
    private bool _refreshing;
    private bool _suppressLogin;
    private bool _live;
    private bool _timerActive;
    private long? _shownEntryId;
    private List<CategoryChoice> _categories = [new CategoryChoice(null, "No category")];

    public FlyoutWindow(DaemonSupervisor daemon)
    {
        _daemon = daemon;
        InitializeComponent();
        ConfigureChrome();
        AppWindow.Closing += OnClosing;
        LoadLoginSwitch();

        _timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
        _timer.Tick += async (_, _) =>
        {
            if (_visible)
            {
                await RefreshAsync();
            }
        };
        _timer.Start();
    }

    public void Toggle()
    {
        if (DispatcherQueue.HasThreadAccess)
        {
            ToggleCore();
        }
        else
        {
            DispatcherQueue.TryEnqueue(ToggleCore);
        }
    }

    public async Task BootstrapAsync()
    {
        var online = await _daemon.EnsureRunningAsync(_api);
        if (!online && _daemon.DaemonPath == null)
        {
            NoticeText.Text = "Could not find time.exe beside TimeApp.";
        }
        else if (!online)
        {
            NoticeText.Text = "The tracker did not come online.";
        }

        await RefreshAsync();
    }

    private void ConfigureChrome()
    {
        ExtendsContentIntoTitleBar = true;
        AppWindow.Resize(new SizeInt32(FlyoutWidth, FlyoutHeight));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.IsResizable = false;
            presenter.IsMaximizable = false;
            presenter.IsMinimizable = false;
            presenter.SetBorderAndTitleBar(true, false);
        }

        var canvas = Color.FromArgb(255, 0x06, 0x07, 0x09);
        var ink = Color.FromArgb(255, 0xF2, 0xF4, 0xF8);
        var title = AppWindow.TitleBar;
        title.BackgroundColor = canvas;
        title.InactiveBackgroundColor = canvas;
        title.ButtonBackgroundColor = canvas;
        title.ButtonInactiveBackgroundColor = canvas;
        title.ButtonForegroundColor = ink;
        title.ButtonInactiveForegroundColor = ink;
    }

    private void ToggleCore()
    {
        if (_visible)
        {
            HideFlyout();
            return;
        }

        PositionNearCursor();
        AppWindow.Show();
        Activate();
        _visible = true;
        _ = RefreshAsync();
    }

    private void HideFlyout()
    {
        AppWindow.Hide();
        _visible = false;
    }

    private void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (_allowClose)
        {
            _timer.Stop();
            _api.Dispose();
            return;
        }

        args.Cancel = true;
        HideFlyout();
    }

    private async void OnStartDaemon(object sender, RoutedEventArgs e)
    {
        StartDaemonButton.IsEnabled = false;
        try
        {
            await BootstrapAsync();
        }
        finally
        {
            StartDaemonButton.IsEnabled = true;
        }
    }

    private async void OnTimerClick(object sender, RoutedEventArgs e)
    {
        var token = _daemon.Token;
        if (token == null)
        {
            return;
        }

        TimerButton.IsEnabled = false;
        try
        {
            if (_timerActive)
            {
                await _api.StopTimerAsync(token);
                _shownEntryId = null;
            }
            else
            {
                var choice = CategoryBox.SelectedItem as CategoryChoice;
                await _api.StartTimerAsync(token, DescriptionBox.Text.Trim(), choice?.Id);
            }
        }
        catch (HttpRequestException)
        {
            NoticeText.Text = "The tracker did not accept the timer.";
        }
        catch (TaskCanceledException)
        {
            NoticeText.Text = "The tracker did not respond.";
        }
        finally
        {
            TimerButton.IsEnabled = true;
        }

        await RefreshAsync();
    }

    private void OnLoginToggled(object sender, RoutedEventArgs e)
    {
        if (_suppressLogin)
        {
            return;
        }

        try
        {
            if (LoginSwitch.IsOn)
            {
                LoginStartup.Install();
            }
            else
            {
                LoginStartup.Uninstall();
            }
        }
        catch (IOException)
        {
            LoadLoginSwitch();
            NoticeText.Text = "Could not update Run at login.";
        }
        catch (UnauthorizedAccessException)
        {
            LoadLoginSwitch();
            NoticeText.Text = "Could not update Run at login.";
        }
        catch (InvalidOperationException)
        {
            LoadLoginSwitch();
            NoticeText.Text = "Could not update Run at login.";
        }
    }

    private void OnQuit(object sender, RoutedEventArgs e)
    {
        _allowClose = true;
        Close();
    }

    private async Task RefreshAsync()
    {
        if (_refreshing)
        {
            return;
        }

        _refreshing = true;
        try
        {
            _live = await _api.IsHealthyAsync();
            if (_live)
            {
                _daemon.ReadToken();
            }

            ConnectionText.Text = _live ? "Live" : "Offline";
            ConnectionText.Foreground = _live ? _emerald : _coral;
            StartDaemonButton.Visibility = _live ? Visibility.Collapsed : Visibility.Visible;

            var token = _daemon.Token;
            if (!_live || token == null)
            {
                CurrentAppText.Text = "—";
                ActiveTimeText.Text = "0m";
                PulseText.Text = "—";
                PulseText.Foreground = _gold;
                ClearCategories();
                return;
            }

            if (NoticeText.Text.StartsWith("Could not find", StringComparison.Ordinal)
                || NoticeText.Text.StartsWith("The tracker did not come", StringComparison.Ordinal))
            {
                NoticeText.Text = "";
            }

            var status = await _api.GetStatusAsync(token);
            var appName = status?.CurrentAppName;
            CurrentAppText.Text = string.IsNullOrWhiteSpace(appName) ? "—" : appName;

            var today = DateTime.Today;
            var from = new DateTimeOffset(today).ToUnixTimeSeconds();
            var to = DateTimeOffset.Now.ToUnixTimeSeconds();
            var summary = await _api.GetSummaryAsync(token, from, to);
            if (summary != null)
            {
                ActiveTimeText.Text = FormatDuration(summary.TotalActiveSecs);
                var pulse = summary.ProductivityPulse;
                PulseText.Text = Math.Round(pulse).ToString("0");
                PulseText.Foreground = pulse >= 70 ? _emerald : pulse >= 45 ? _gold : _coral;
                ShowTopCategories(summary.ByCategory);
            }

            var categories = await _api.GetCategoriesAsync(token);
            if (categories != null)
            {
                UpdateCategoryChoices(categories);
            }

            var timer = await _api.GetTimerAsync(token);
            ApplyTimer(timer?.Active);
        }
        catch (HttpRequestException)
        {
            NoticeText.Text = "Could not read the local tracker.";
        }
        catch (TaskCanceledException)
        {
            NoticeText.Text = "The tracker did not respond.";
        }
        catch (System.Text.Json.JsonException)
        {
            NoticeText.Text = "Could not read the local tracker.";
        }
        finally
        {
            _refreshing = false;
        }
    }

    private void ApplyTimer(ManualEntry? active)
    {
        _timerActive = active != null;
        TimerButton.Content = _timerActive ? "Stop" : "Start";
        DescriptionBox.IsEnabled = !_timerActive;
        CategoryBox.IsEnabled = !_timerActive;
        if (active == null || active.Id == _shownEntryId)
        {
            return;
        }

        _shownEntryId = active.Id;
        DescriptionBox.Text = active.Description;
        var match = _categories.Find(choice => choice.Id == active.CategoryId);
        if (match != null)
        {
            CategoryBox.SelectedItem = match;
        }
    }

    private void UpdateCategoryChoices(List<Category> categories)
    {
        var next = new List<CategoryChoice> { new(null, "No category") };
        next.AddRange(categories.Select(category => new CategoryChoice(category.Id, category.Name)));
        if (next.Select(choice => choice.Id).SequenceEqual(_categories.Select(choice => choice.Id)))
        {
            return;
        }

        var selected = (CategoryBox.SelectedItem as CategoryChoice)?.Id;
        _categories = next;
        CategoryBox.ItemsSource = _categories;
        CategoryBox.SelectedItem = _categories.Find(choice => choice.Id == selected) ?? _categories[0];
    }

    private void ShowTopCategories(List<CategorySummary> categories)
    {
        var top = categories
            .Where(category => category.DurationSecs > 0)
            .OrderByDescending(category => category.DurationSecs)
            .Take(3)
            .ToList();
        Category1Text.Text = Line(top, 0);
        Category2Text.Text = Line(top, 1);
        Category3Text.Text = Line(top, 2);
    }

    private void ClearCategories()
    {
        Category1Text.Text = "";
        Category2Text.Text = "";
        Category3Text.Text = "";
    }

    private static string Line(IReadOnlyList<CategorySummary> top, int index)
    {
        if (index >= top.Count)
        {
            return "";
        }

        return $"{top[index].CategoryName}  {FormatDuration(top[index].DurationSecs)}";
    }

    private static string FormatDuration(long seconds)
    {
        if (seconds < 60)
        {
            return $"{seconds}s";
        }

        var hours = seconds / 3600;
        var minutes = (seconds % 3600) / 60;
        return hours > 0 ? $"{hours}h {minutes}m" : $"{minutes}m";
    }

    private void LoadLoginSwitch()
    {
        _suppressLogin = true;
        LoginSwitch.IsOn = LoginStartup.IsInstalled;
        _suppressLogin = false;
    }

    private void PositionNearCursor()
    {
        if (!GetCursorPos(out var cursor))
        {
            return;
        }

        var work = new NativeRect { Left = 0, Top = 0, Right = cursor.X + FlyoutWidth, Bottom = cursor.Y + FlyoutHeight };
        SystemParametersInfo(SpiGetWorkArea, 0, ref work, 0);

        var x = cursor.X - FlyoutWidth + 28;
        var y = cursor.Y - FlyoutHeight - 12;
        if (y < work.Top)
        {
            y = cursor.Y + 12;
        }

        if (x < work.Left)
        {
            x = work.Left;
        }

        if (x + FlyoutWidth > work.Right)
        {
            x = Math.Max(work.Left, work.Right - FlyoutWidth);
        }

        if (y + FlyoutHeight > work.Bottom)
        {
            y = Math.Max(work.Top, work.Bottom - FlyoutHeight);
        }

        AppWindow.Move(new PointInt32(x, y));
    }

    private static SolidColorBrush Brush(byte r, byte g, byte b) =>
        new(Color.FromArgb(255, r, g, b));

    private sealed class CategoryChoice
    {
        public CategoryChoice(long? id, string name)
        {
            Id = id;
            Name = name;
        }

        public long? Id { get; }

        public string Name { get; }

        public override string ToString() => Name;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativePoint
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRect
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [DllImport("user32.dll")]
    private static extern bool GetCursorPos(out NativePoint lpPoint);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool SystemParametersInfo(uint uiAction, uint uiParam, ref NativeRect pvParam, uint fWinIni);
}
