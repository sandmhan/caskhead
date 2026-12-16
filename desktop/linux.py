#!/usr/bin/env python3
"""Private WebKitGTK viewer; launched only by `caskhead desktop` via inherited FDs."""
import fcntl
import os
import re
import select
import socket
import stat
import sys
import tempfile
from pathlib import Path
from urllib.parse import urlsplit


def launch_record(record):
    if re.fullmatch(rb'[a-f0-9]{64}\n', record) is None:
        raise ValueError('invalid desktop launch record')
    return record[:-1].decode('ascii')


def read_launch(fd, timeout_ms=3000):
    # Linux reports named FIFOs as S_IFIFO too. Only an anonymous pipe
    # has this kernel-generated descriptor target, even after unlink.
    if (not re.fullmatch(r'pipe:\[[0-9]+\]', os.readlink(f'/proc/self/fd/{fd}'))
            or fcntl.fcntl(fd, fcntl.F_GETFL) & os.O_ACCMODE != os.O_RDONLY):
        raise ValueError('invalid desktop launch pipe')
    os.set_blocking(fd, False)
    lease = select.poll()
    lease.register(fd, select.POLLIN)
    if not lease.poll(timeout_ms):
        raise ValueError('missing desktop launch record')
    # Rust sends one atomic 65-byte pipe write. Reject short records,
    # queued extra input and a lease already closed before provisioning.
    # A packet-mode pipe discards the rest of a short read. Read one
    # byte past the record so a long packet cannot look valid at poll().
    proof = launch_record(os.read(fd, 66))
    if lease.poll(0):
        raise ValueError('desktop lease ended')
    return proof


def app_uri(origin, uri):
    if not isinstance(uri, str) or not uri.startswith(origin + '/owner'):
        return False
    tail = uri[len(origin):].split('#', 1)[0]
    return (re.fullmatch(r'/owner(?:/[A-Za-z0-9._-]+)*/?', tail) is not None
            and not any(part in ('.', '..') for part in tail.split('/')))


def startup_page(collection, uri, status, mime, declared, disposition, supported):
    """Allow only the bootstrap collection and its HTML timeout, conflict and read-error pages."""
    # Require the HTTP type as well as WebKit's (potentially sniffed) MIME.
    # Unknown or ambiguous dispositions must not start a download.
    inline = (disposition is None or (',' not in disposition
              and disposition.partition(';')[0].strip().lower() == 'inline'))
    return (uri == collection and status in (200, 408, 409, 500) and supported
            and mime == 'text/html' and declared is not None
            and declared.partition(';')[0].strip().lower() == 'text/html' and inline)


def flight_return(origin, uri, previous):
    # Only offer Back from a read-only display to its matching host page.
    # Do not add generic navigation that could abandon a different draft.
    if not app_uri(origin, uri):
        return False
    page = re.fullmatch(r'/owner/flights/[0-9a-f]{32}/(?:sheet|results)', uri[len(origin):])
    return page is not None and previous == uri.rsplit('/', 1)[0]


def publish_private_export(staged, target, received):
    fd = os.open(staged, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        info = os.fstat(fd)
        # Never change permissions on a file that has another name.
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or info.st_uid != os.geteuid():
            raise OSError('not a private staged file')
        # Even an empty collection produces CSV headers or a nonempty ZIP.
        if not received or info.st_size != received:
            raise OSError('incomplete staged export')
        # A default ACL can bypass umask. Restrict and verify before publication.
        os.fchmod(fd, 0o600)
        if stat.S_IMODE(os.fstat(fd).st_mode) != 0o600:
            raise OSError('export permissions not private')
        # Link the checked inode, not a fresh lookup of the staged pathname.
        descriptors = os.open('/proc/self/fd', os.O_PATH | os.O_DIRECTORY)
        try:
            os.link(str(fd), target, src_dir_fd=descriptors, follow_symlinks=True)
        finally:
            os.close(descriptors)
    finally:
        os.close(fd)


def save_export(download, destination, notice):
    if destination is None:  # User cancelled the chooser.
        download.cancel()
        return
    target = Path(destination)
    try:
        if os.path.lexists(target):
            raise FileExistsError
        # WebKit must never write directly to a user-selected backup path.
        staging = tempfile.TemporaryDirectory(dir=target.parent, prefix='.caskhead-')
        try:
            # WebKit may create a readable file before the finished callback.
            info = os.lstat(staging.name)
            if (not stat.S_ISDIR(info.st_mode) or info.st_uid != os.geteuid()
                    or info.st_mode & 0o777 != 0o700):
                raise OSError('not a private staging directory')
        except OSError:
            staging.cleanup()
            raise
    except OSError:
        download.cancel()
        notice('Export not saved')
        return
    staged = Path(staging.name, 'export')
    failed = False

    def download_failed(_item, _error):
        nonlocal failed
        failed = True

    def finished(item):
        # WebKit emits finished even on failure. Publish only a complete file,
        # atomically refusing an existing name even if it appeared mid-save.
        try:
            with staging:
                if not failed:
                    publish_private_export(staged, target, item.get_received_data_length())
        except OSError:
            notice('Export not saved')
            return
        if failed:
            notice('Export not saved')

    download.connect('failed', download_failed)
    download.connect('finished', finished)
    download.set_allow_overwrite(False)
    download.set_destination(staged.as_uri())


def connect_page_zoom(window, view, Gdk, Gtk):
    """Bind in-place page zoom from 50% to 250% in 25-point steps."""
    steps = {'plus': 0.25, 'equal': 0.25, 'KP_Add': 0.25, 'KP_Equal': 0.25,
             'minus': -0.25, 'KP_Subtract': -0.25, '0': 0, 'KP_0': 0}
    # Ignore lock keys and allow Shift to produce the desired symbol on the user's layout.
    modifiers = Gtk.accelerator_get_default_mod_mask() & ~int(Gdk.ModifierType.SHIFT_MASK)

    def on_key(_window, event):
        if event.state & modifiers != Gdk.ModifierType.CONTROL_MASK:
            return False
        step = steps.get(Gdk.keyval_name(event.keyval))
        if step is None:
            return False
        # Native page zoom changes the existing view in place, without touching its draft or focus.
        current = view.get_zoom_level()
        level = min(2.5, max(0.5, current + step)) if step else 1.0
        if level != current:
            view.set_zoom_level(level)
        return True

    # Handle zoom before GtkWindow dispatches the key to the focused widget.
    window.connect('key-press-event', on_key)


def deny_page_print(_view, _operation):
    # Only the native keyboard action may open a print dialog, never page script.
    return True


class CatalogPrint:
    """Allow only a completed, successful catalog load to open a native print dialog."""

    def __init__(self, origin, window, view, Gdk, Gtk, WebKit2, notice):
        self.origin, self.window, self.view = origin, window, view
        self.Gdk, self.Gtk, self.WebKit2, self.notice = Gdk, Gtk, WebKit2, notice
        self.modifiers = Gtk.accelerator_get_default_mod_mask()
        self.candidate = self.ready = None
        self.operation = None
        self.closing = False

    def begin_navigation(self, uri):
        # A blocked destination leaves the completed catalog on screen.
        if not app_uri(self.origin, uri):
            return False
        self.started()
        return True

    def started(self):
        self.candidate = self.ready = None

    def response(self, uri, status, mime):
        self.candidate = None
        if not isinstance(uri, str) or not uri.startswith(self.origin + '/owner/print/'):
            return
        version = uri[len(self.origin + '/owner/print/'):]
        if (re.fullmatch(r'(?:0|[1-9][0-9]{0,19})', version) is not None
                and int(version) <= 18446744073709551615 and status == 200 and mime == 'text/html'):
            self.candidate = uri

    def failed(self):
        self.candidate = self.ready = None

    def finished(self):
        self.ready = self.candidate if self.candidate == self.view.get_uri() else None
        self.candidate = None

    def close(self):
        self.closing = True
        self.candidate = self.ready = None
        if self.operation is not None:
            # WebKit runs a nested GTK loop. Quitting the outer loop alone
            # leaves the print dialog alive after the launcher lease ends.
            # This private process owns only the one closing window.
            for dialog in self.Gtk.Window.list_toplevels():
                if isinstance(dialog, self.Gtk.Dialog):
                    dialog.response(self.Gtk.ResponseType.CANCEL)

    def on_key(self, _window, event):
        if (event.state & self.modifiers != self.Gdk.ModifierType.CONTROL_MASK
                or self.Gdk.keyval_name(event.keyval) not in ('p', 'P')):
            return False
        # Consume Ctrl+P even when ineligible: never pass it to a web page.
        if self.closing or self.operation is not None or not self.ready or self.view.get_uri() != self.ready:
            return True
        operation = None
        try:
            operation = self.WebKit2.PrintOperation.new(self.view)
            self.operation = operation
            error = [False]

            def failed(_operation, _error):
                error[0] = True

            def finished(_operation):
                if self.operation is operation:
                    self.operation = None
                if error[0] and not self.closing:
                    self.notice()

            operation.connect('failed', failed)
            operation.connect('finished', finished)
            result = operation.run_dialog(self.window)
            if result != self.WebKit2.PrintOperationResponse.PRINT and self.operation is operation:
                self.operation = None
        except Exception:
            if self.operation is operation:
                self.operation = None
            if not self.closing:
                self.notice()
        return True


def run(origin, credential):
    import gi
    gi.require_version('Gdk', '3.0')
    gi.require_version('Gtk', '3.0')
    gi.require_version('WebKit2', '4.1')
    gi.require_version('Soup', '3.0')
    from gi.repository import Gdk, GLib, GLibUnix, Gtk, Soup, WebKit2

    GLib.set_prgname('caskhead')
    GLib.set_application_name('Caskhead')
    if not Gtk.init_check()[0]:
        return 1
    window = Gtk.Window(title='Caskhead')
    window.set_default_size(1080, 760)
    context = WebKit2.WebContext.new_ephemeral()
    context.set_sandbox_enabled(True)
    context.get_website_data_manager().set_network_proxy_settings(WebKit2.NetworkProxyMode.NO_PROXY, None)
    view = WebKit2.WebView.new_with_context(context)
    if not context.is_ephemeral() or not view.is_ephemeral():
        return 1
    settings = view.get_settings()
    settings.set_enable_developer_extras(False)
    settings.set_enable_html5_local_storage(False)
    settings.set_enable_html5_database(False)
    settings.set_enable_page_cache(False)
    # The collection UI needs no GPU; permit ordinary software-rendered desktops.
    settings.set_hardware_acceleration_policy(WebKit2.HardwareAccelerationPolicy.NEVER)
    settings.set_enable_webrtc(False)
    settings.set_javascript_can_open_windows_automatically(False)
    layout = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    back = Gtk.Button.new_with_mnemonic('_Back to private flight')
    back.set_halign(Gtk.Align.START)
    back.set_no_show_all(True)
    layout.pack_start(back, False, False, 0)
    layout.pack_start(view, True, True, 0)
    window.add(layout)
    failed = False
    closing = False
    collection = origin + '/owner/collection'
    starting = False
    startup_accepted = False
    active_downloads = set()
    export_choosers = {}

    def dismiss_export_chooser(download):
        chooser = export_choosers.pop(download, None)
        if chooser is not None:
            chooser.destroy()

    def alert(primary, secondary, kind=Gtk.MessageType.ERROR, buttons=Gtk.ButtonsType.CLOSE):
        dialog = Gtk.MessageDialog(transient_for=window, modal=True, destroy_with_parent=True,
                                   message_type=kind, buttons=buttons, text=primary)
        dialog.format_secondary_text(secondary)
        return dialog

    def on_close(*_):
        if closing:
            return False
        dialog = alert('Close Caskhead?', 'Unsaved changes in this window will be lost. '
                       'If a save was interrupted, check the collection after reopening before trying again.',
                       Gtk.MessageType.QUESTION, Gtk.ButtonsType.NONE)
        dialog.add_button('Keep open', Gtk.ResponseType.CANCEL)
        dialog.add_button('Close', Gtk.ResponseType.ACCEPT)
        dialog.set_default_response(Gtk.ResponseType.CANCEL)
        close = dialog.run() == Gtk.ResponseType.ACCEPT
        dialog.destroy()
        return not close

    def destroyed(*_):
        nonlocal closing
        closing = True
        for download in tuple(export_choosers):
            dismiss_export_chooser(download)
        catalog_print.close()
        for download in tuple(active_downloads):
            download.cancel()
        Gtk.main_quit()

    def parent_gone(*_):
        # The only legal post-provisioning pipe event is EOF. Never accept any
        # second record, attempt to renew, or read from the pipe in WebKit.
        window.destroy()
        return GLib.SOURCE_REMOVE

    def fail_viewer():
        nonlocal failed
        if not closing:
            failed = True
            window.destroy()

    def startup_timeout():
        # Bound both cookie installation and the first document, never idle time.
        if not startup_accepted or starting:
            fail_viewer()
        return GLib.SOURCE_REMOVE

    def decide(_view, decision, kind):
        nonlocal startup_accepted
        if closing:
            decision.ignore()
            return True
        if kind == WebKit2.PolicyDecisionType.RESPONSE:
            if not decision.is_main_frame_main_resource():
                return False
            response = decision.get_response()
            if starting and not startup_accepted:
                try:
                    headers = response.get_http_headers()
                    startup_accepted = headers is not None and startup_page(
                        collection, response.get_uri(), response.get_status_code(), response.get_mime_type(),
                        headers.get_one('Content-Type'), headers.get_list('Content-Disposition'),
                        decision.is_mime_type_supported())
                except UnicodeError:
                    # An undecodable header must not fall through to WebKit's default policy.
                    startup_accepted = False
                if startup_accepted:
                    return False
                decision.ignore()
                fail_viewer()
                return True
            uri = response.get_uri()
            catalog_print.response(uri, response.get_status_code(), response.get_mime_type())
            if not app_uri(origin, uri) or not decision.is_mime_type_supported():
                catalog_print.failed()
                decision.ignore()
                return True
            return False
        action = decision.get_navigation_action()
        request = action.get_request()
        uri = request.get_uri()
        if starting and not startup_accepted:
            # A redirect is not the launch document, even if it targets itself.
            if (kind == WebKit2.PolicyDecisionType.NAVIGATION_ACTION and uri == collection
                    and request.get_http_method() == 'GET' and not action.is_redirect()):
                return False
            decision.ignore()
            fail_viewer()
            return True
        if kind == WebKit2.PolicyDecisionType.NEW_WINDOW_ACTION:
            decision.ignore()
            # The app has one view. Open app-owned, user-clicked GET links in
            # that view, never a popup, external browser or helper application.
            if action.is_user_gesture() and request.get_http_method() == 'GET' and catalog_print.begin_navigation(uri):
                view.load_uri(uri)
            return True
        if catalog_print.begin_navigation(uri):
            return False
        if uri and uri.startswith('blob:' + origin + '/'):
            # App-owned CSV/ZIP links use `download`. Do not render blob pages.
            # A supported blob response is still blocked by the response rule.
            return False
        decision.ignore()
        return True

    def can_return_to_flight():
        previous = view.get_back_forward_list().get_back_item()
        return flight_return(origin, view.get_uri(), previous.get_uri() if previous else None)

    def load_changed(_view, event):
        nonlocal starting
        if closing:
            return
        if event == WebKit2.LoadEvent.STARTED:
            catalog_print.started()
            back.hide()
        elif event == WebKit2.LoadEvent.COMMITTED and starting:
            # The page can already be interactive while images are pending.
            # A normal navigation then cancels this load before FINISHED.
            if not startup_accepted or view.get_uri() != collection:
                fail_viewer()
                return
            starting = False
        elif event == WebKit2.LoadEvent.FINISHED:
            if starting:
                fail_viewer()
                return
            catalog_print.finished()
            back.set_visible(can_return_to_flight())

    def load_failed(*_):
        catalog_print.failed()
        if starting:
            fail_viewer()
            return True  # Suppress WebKit's default load error page.
        return False

    def authenticate(_view, request):
        if starting and not startup_accepted:
            # A challenge can precede response policy; never prompt or retry.
            request.cancel()
            fail_viewer()
            return True
        return False

    def return_to_flight(_button):
        if can_return_to_flight():
            view.go_back()

    def export_notice(title):
        if closing:
            return
        dialog = alert(title, 'Check the destination and available space. '
                       'Choose a new name in a private local folder. Verify the file before relying on it.')
        dialog.connect('response', lambda dialog, _response: dialog.destroy())
        dialog.show_all()

    def download_started(_context, download):
        if starting:
            download.cancel()
            fail_viewer()
            return
        uri = download.get_request().get_uri()
        if closing or download.get_web_view() != view or not (
            (uri and uri.startswith('blob:' + origin + '/'))
            or (app_uri(origin, uri) and urlsplit(uri).path in ('/owner/export.csv', '/owner/backup.zip'))
        ):
            download.cancel()
            return
        active_downloads.add(download)

        def finished(item):
            active_downloads.discard(item)
            dismiss_export_chooser(item)

        download.connect('finished', finished)

        def destination(item, filename):
            if closing or filename not in ('caskhead.csv', 'caskhead-raw.csv', 'caskhead.zip'):
                item.cancel()
                return True
            chooser = Gtk.FileChooserNative.new('Save private export', window,
                                                Gtk.FileChooserAction.SAVE, 'Save', 'Cancel')
            chooser.set_local_only(True)
            chooser.set_modal(True)
            chooser.set_current_name(filename)

            def selected(dialog, response):
                if closing or export_choosers.get(item) is not dialog:
                    return
                path = dialog.get_filename() if response == Gtk.ResponseType.ACCEPT else None
                dismiss_export_chooser(item)
                save_export(item, path, export_notice)

            export_choosers[item] = chooser
            chooser.connect('response', selected)
            # WebKit 2.40+ waits for an explicit destination or cancellation
            # when handled here. Avoid a nested GTK loop so EOF can close it.
            chooser.show()
            return True

        download.connect('decide-destination', destination)

    def web_process_terminated(*_):
        fail_viewer()

    def deny_permission(_view, permission):
        permission.deny()
        return True

    def print_notice():
        if not closing:
            dialog = alert('Catalog not printed', 'Check your printer and try again from the catalog.')
            dialog.connect('response', lambda dialog, _response: dialog.destroy())
            dialog.show_all()

    catalog_print = CatalogPrint(origin, window, view, Gdk, Gtk, WebKit2, print_notice)
    window.connect('key-press-event', catalog_print.on_key)
    view.connect('permission-request', deny_permission)
    view.connect('context-menu', lambda *_: True)
    view.connect('print', deny_page_print)
    view.connect('decide-policy', decide)
    view.connect('authenticate', authenticate)
    view.connect('load-changed', load_changed)
    view.connect('load-failed', load_failed)
    view.connect('web-process-terminated', web_process_terminated)
    back.connect('clicked', return_to_flight)
    context.connect('download-started', download_started)
    connect_page_zoom(window, view, Gdk, Gtk)
    window.connect('delete-event', on_close)
    window.connect('destroy', destroyed)
    GLibUnix.fd_add_full(GLib.PRIORITY_HIGH, 0, GLib.IO_IN | GLib.IO_HUP | GLib.IO_ERR, parent_gone)
    manager = context.get_cookie_manager()
    cookie = Soup.Cookie.new('caskhead_owner', credential, '127.0.0.1', '/owner', -1)
    cookie.set_http_only(True)
    cookie.set_same_site_policy(Soup.SameSitePolicy.STRICT)

    def provisioned(source, result):
        nonlocal starting
        try:
            ready = source.add_cookie_finish(result)
        except GLib.Error:
            ready = False
        if not ready:
            fail_viewer()
        elif not closing:
            starting = True
            view.load_uri(collection)

    # Start only after the isolated jar contains the cookie. Neither page JS
    # nor an HTTP response ever receives or injects the launcher proof.
    GLib.timeout_add_seconds(15, startup_timeout)
    manager.add_cookie(cookie, None, provisioned)
    window.show_all()
    Gtk.main()
    return int(failed)


def main():
    # FD 1 is a listening socket, not an output stream. Keep it reserved for
    # the lifetime of the WebKit context even if the parent process dies.
    with socket.socket(fileno=1) as listener:
        if listener.family != socket.AF_INET or not listener.getsockopt(socket.SOL_SOCKET, socket.SO_ACCEPTCONN):
            return 1
        host, port = listener.getsockname()
        if host != '127.0.0.1' or not 0 < port < 65536:
            return 1
        # Do not leak the lease or listener to WebKit subprocesses.
        os.set_inheritable(0, False)
        os.set_inheritable(1, False)
        proof = read_launch(0)
        origin = 'http://127.0.0.1' + (f':{port}' if port != 80 else '')
        return run(origin, proof)


if __name__ == '__main__':
    try:
        sys.exit(main())
    except Exception:
        # Do not print exceptions that may contain a URL, path or launch data.
        sys.stderr.write('Caskhead private viewer could not start.\n')
        sys.exit(1)
