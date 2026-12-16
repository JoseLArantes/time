import Gio from 'gi://Gio';
import Shell from 'gi://Shell';

const BUS_NAME = 'com.time.tracker.Shell';
const OBJECT_PATH = '/com/time/tracker/Shell';
const INTERFACE_XML = `
<node>
  <interface name="com.time.tracker.Shell">
    <method name="GetFocus">
      <arg type="s" direction="out" name="appId"/>
      <arg type="s" direction="out" name="title"/>
    </method>
  </interface>
</node>`;

export default class TimeTrackerExtension {
    enable() {
        this._exported = Gio.DBusExportedObject.wrapJSObject(INTERFACE_XML, {
            GetFocus: () => {
                const window = global.display.get_focus_window();
                if (!window) {
                    return ['', ''];
                }
                const app = Shell.WindowTracker.get_default().get_window_app(window);
                const appId = app ? app.get_id() : '';
                return [appId || '', window.get_title() || ''];
            },
        });
        this._exported.export(Gio.DBus.session, OBJECT_PATH);
        this._ownerId = Gio.DBus.session.own_name(
            BUS_NAME,
            Gio.BusNameOwnerFlags.NONE,
            null,
            null
        );
    }

    disable() {
        if (this._ownerId) {
            Gio.DBus.session.unown_name(this._ownerId);
            this._ownerId = 0;
        }
        if (this._exported) {
            this._exported.unexport();
            this._exported = null;
        }
    }
}
