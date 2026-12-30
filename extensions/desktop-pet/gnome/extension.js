import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const iface = `<node>
    <interface name="io.github.airoom.DesktopPet">
        <method name="ReadPointer">
            <arg direction="out" type="i" name="x"/>
            <arg direction="out" type="i" name="y"/>
            <arg direction="out" type="i" name="width"/>
            <arg direction="out" type="i" name="height"/>
            <arg direction="out" type="b" name="dragging"/>
        </method>
    </interface>
</node>`;

async function installedPet(pid) {
    const fileId = async parts => {
        const file = Gio.File.new_for_path(GLib.build_filenamev(parts));
        const info = await file.query_info_async('id::file', Gio.FileQueryInfoFlags.NONE,
            GLib.PRIORITY_DEFAULT, null);
        return info.get_attribute_string('id::file');
    };
    const executable = await fileId([GLib.DIR_SEPARATOR_S, 'proc', String(pid), 'exe']);
    return executable && executable === await fileId([GLib.get_home_dir(), '.airoom',
        'plugins', 'desktop-pet', 'airoom-plugin-desktop-pet']);
}

export default class PetPointer extends Extension {
    enable() {
        this._object = Gio.DBusExportedObject.wrapJSObject(iface, this);
        this._object.export(Gio.DBus.session, '/io/github/airoom/DesktopPet');
    }

    disable() {
        this._object.unexport();
        this._object = null;
        this._client = null;
    }

    async ReadPointerAsync(_args, invocation) {
        const sender = invocation.get_sender();
        const deny = () => invocation.return_dbus_error(
            'org.freedesktop.DBus.Error.AccessDenied', 'Visible desktop pet required');
        try {
            if (this._client?.sender !== sender) {
                const reply = await Gio.DBus.session.call('org.freedesktop.DBus',
                    '/org/freedesktop/DBus', 'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
                    new GLib.Variant('(s)', [sender]), new GLib.VariantType('(u)'),
                    Gio.DBusCallFlags.NONE, 200, null);
                const [pid] = reply.deepUnpack();
                const actor = global.get_window_actors().find(a =>
                    a.meta_window?.get_pid() === pid &&
                    a.meta_window.get_wm_class() === 'Airoom-plugin-desktop-pet' &&
                    a.meta_window.get_title() === 'airoom · Roomies');
                if (!actor || !await installedPet(pid) || !this._object)
                    return deny();
                this._client = {sender, actor};
            }
            const {actor} = this._client;
            if (!actor.mapped || !actor.meta_window || Main.sessionMode.isLocked) {
                this._client = null;
                return deny();
            }
            const [x, y, mask] = global.get_pointer();
            const dragging = Boolean(mask & (Clutter.ModifierType.BUTTON1_MASK |
                Clutter.ModifierType.BUTTON3_MASK));
            invocation.return_value(new GLib.Variant('(iiiib)',
                [x, y, global.stage.width, global.stage.height, dragging]));
        } catch {
            this._client = null;
            deny();
        }
    }
}
