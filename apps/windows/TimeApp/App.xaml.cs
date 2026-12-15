using Microsoft.UI.Xaml;

namespace TimeApp;

public partial class App : Application
{
    private DaemonSupervisor? _daemon;
    private FlyoutWindow? _window;
    private TrayIcon? _tray;

    public App()
    {
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        _daemon = new DaemonSupervisor();
        _window = new FlyoutWindow(_daemon);
        _tray = new TrayIcon(_window.Toggle);
        if (!_tray.Add())
        {
            _window.Activate();
        }

        _window.Closed += (_, _) =>
        {
            _tray?.Remove();
            _daemon?.StopIfOwned();
        };

        _ = _window.BootstrapAsync();
    }
}
