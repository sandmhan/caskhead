"""Lightweight adapter tests. The smoke tests use real GTK/WebKit and synthetic pages."""
from contextlib import contextmanager
import http.server
import os
from pathlib import Path
import queue
import secrets
import stat
import subprocess
import sys
import threading
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
from urllib.parse import unquote, urlsplit

from linux import app_uri, flight_return, launch_record, startup_page


class Policy(unittest.TestCase):
    def test_startup_collection_response_keeps_only_html_success_and_recovery(self):
        uri = 'http://127.0.0.1:4567/owner/collection'
        for status in (200, 204, 206, 302, 401, 403, 404, 408, 409, 500, 503):
            with self.subTest(status=status):
                self.assertEqual(startup_page(uri, uri, status, 'text/html',
                                              'text/html; charset=utf-8', None, True),
                                 status in (200, 408, 409, 500))

    def test_startup_requires_declared_and_supported_html_without_attachment(self):
        uri = 'http://127.0.0.1:4567/owner/collection'
        for mime, declared, disposition, supported, accepted in (
            ('text/html', 'Text/HTML; charset=utf-8', 'Inline; filename=collection.html', True, True),
            ('text/plain', 'text/plain', None, True, False),
            ('text/html', 'text/plain', None, True, False),  # Sniffing cannot replace the header.
            ('text/html', None, None, True, False),
            ('application/xhtml+xml', 'text/html', None, True, False),
            ('text/html', 'text/html', None, False, False),
            ('text/html', 'text/html', ' ATTACHMENT; filename=collection.html', True, False),
            ('text/html', 'text/html', 'inline, attachment', True, False),
        ):
            with self.subTest(mime=mime, declared=declared, disposition=disposition, supported=supported):
                self.assertEqual(startup_page(uri, uri, 200, mime, declared, disposition, supported),
                                 accepted)

    def test_startup_collection_url_is_exact(self):
        uri = 'http://127.0.0.1:4567/owner/collection'
        for other in (uri + '/', uri + '#fragment', uri + '?page=1', uri + '/2',
                      uri.replace(':4567', ':4568')):
            with self.subTest(uri=other):
                self.assertFalse(startup_page(uri, other, 200, 'text/html', 'text/html', None, True))

    def test_only_exact_app_origins_and_owner_paths_can_navigate(self):
        origin = 'http://127.0.0.1:4567'
        for path in ('/owner', '/owner/collection', '/owner/collection/2#pages'):
            self.assertTrue(app_uri(origin, origin + path))
        for uri in (origin + '/owner/collection?q=private', origin + '/owners',
                    origin + '/other', origin + '@example.invalid/owner',
                    'http://127.0.0.1:7654/owner', 'http://localhost:4567/owner',
                    'https://127.0.0.1:4567/owner', 'file:///owner', 'data:text/html,owner',
                    'blob:' + origin + '/owner', origin + '/owner/../other',
                    origin + '/owner/%2e%2e/other', origin + '/owner/\nother'):
            self.assertFalse(app_uri(origin, uri), uri)

    def test_flight_return_only_targets_the_matching_private_host_page(self):
        origin = 'http://127.0.0.1:4567'
        host = origin + '/owner/flights/' + 'a' * 32
        for suffix in ('/sheet', '/results'):
            self.assertTrue(flight_return(origin, host + suffix, host))
        for uri, previous in ((host, host), (host + '/sheet', None),
                              (host + '/sheet', origin + '/owner/new'),
                              (host + '/sheet', origin + '/owner/flights/' + 'b' * 32),
                              (host + '/sheet?x=1', host),
                              (host + '/sheet', host.replace(':4567', ':4568'))):
            self.assertFalse(flight_return(origin, uri, previous))

    def test_export_preserves_existing_backup_and_reports_write_failures(self):
        from linux import save_export

        with tempfile.TemporaryDirectory() as folder:
            backup = Path(folder, 'caskhead.zip')
            for outcome in ('existing', 'race', 'failed', 'cancel', 'success'):
                with self.subTest(outcome=outcome):
                    backup.unlink(missing_ok=True)
                    if outcome == 'existing':
                        backup.write_bytes(b'previous')
                        backup.chmod(0o640)
                    download, notice = Mock(), Mock()
                    handlers = {}
                    download.connect.side_effect = lambda name, fn: handlers.update({name: fn})
                    save_export(download, None if outcome == 'cancel' else backup, notice)
                    if outcome in ('existing', 'cancel'):
                        download.cancel.assert_called_once()
                        download.set_destination.assert_not_called()
                    else:
                        staged = Path(unquote(urlsplit(download.set_destination.call_args.args[0]).path))
                        self.assertNotEqual(staged, backup)
                        download.get_received_data_length.return_value = staged.write_bytes(b'new')
                        if outcome == 'race':
                            backup.write_bytes(b'previous')
                            backup.chmod(0o640)
                        if outcome == 'failed':
                            handlers['failed'](download, object())
                        # WebKit emits finished even after failed.
                        handlers['finished'](download)
                    if outcome in ('existing', 'race', 'failed'):
                        notice.assert_called_once_with('Export not saved')
                    else:
                        notice.assert_not_called()
                    if outcome in ('existing', 'race'):
                        self.assertEqual(backup.read_bytes(), b'previous')
                        self.assertEqual(stat.S_IMODE(backup.stat().st_mode), 0o640)
                    elif outcome == 'success':
                        self.assertEqual(backup.read_bytes(), b'new')
                    else:
                        self.assertFalse(backup.exists())
                    self.assertEqual(list(Path(folder).iterdir()), [backup] if backup.exists() else [])

    def test_export_refuses_nonprivate_staging_before_download(self):
        from linux import save_export

        with tempfile.TemporaryDirectory() as folder:
            download, notice = Mock(), Mock()
            staging = tempfile.TemporaryDirectory(dir=folder)
            Path(staging.name).chmod(0o755)  # Filesystem did not honor mkdir mode.
            with patch('linux.tempfile.TemporaryDirectory', return_value=staging):
                save_export(download, Path(folder, 'caskhead.csv'), notice)
            download.set_destination.assert_not_called()
            download.cancel.assert_called_once()
            notice.assert_called_once_with('Export not saved')
            self.assertEqual(list(Path(folder).iterdir()), [])

    def _stage_permissive_export(self, target, received=b'private synthetic export'):
        from linux import save_export

        download, notice = Mock(), Mock()
        handlers = {}
        download.connect.side_effect = lambda name, fn: handlers.update({name: fn})
        save_export(download, target, notice)
        staged = Path(unquote(urlsplit(download.set_destination.call_args.args[0]).path))
        download.get_received_data_length.return_value = staged.write_bytes(received)
        staged.chmod(0o644)  # Simulate WebKit's output without relying on the process umask.
        self.assertEqual(stat.S_IMODE(staged.stat().st_mode), 0o644)
        return staged, notice, lambda: handlers['finished'](download)

    def test_export_refuses_empty_download_even_when_sizes_match(self):
        with tempfile.TemporaryDirectory() as folder:
            _, notice, finish = self._stage_permissive_export(Path(folder, 'caskhead.csv'), b'')
            finish()
            self.assertEqual(list(Path(folder).iterdir()), [])
            notice.assert_called_once_with('Export not saved')

    def test_export_refuses_staged_size_mismatch_after_finished(self):
        for contents in (b'', b'partial', b'private synthetic export plus extra'):
            with self.subTest(contents=contents), tempfile.TemporaryDirectory() as folder:
                target = Path(folder, 'caskhead.zip')
                staged, notice, finish = self._stage_permissive_export(target)
                # WebKit reports the original byte count and no download failure.
                staged.write_bytes(contents)
                finish()
                self.assertEqual(list(Path(folder).iterdir()), [])
                notice.assert_called_once_with('Export not saved')

    def test_export_is_owner_only_before_link_and_after_publication(self):
        link = os.link
        for filename in ('caskhead.csv', 'caskhead-raw.csv', 'caskhead.zip'):
            with self.subTest(filename=filename), tempfile.TemporaryDirectory() as folder:
                target = Path(folder, filename)
                _, notice, finish = self._stage_permissive_export(target)
                modes_at_link = []

                def observe_mode(source, destination, **kwargs):
                    source_stat = os.stat(source, dir_fd=kwargs.get('src_dir_fd'))
                    modes_at_link.append(stat.S_IMODE(source_stat.st_mode))
                    return link(source, destination, **kwargs)

                with patch('linux.os.link', side_effect=observe_mode):
                    finish()

                self.assertEqual((modes_at_link, stat.S_IMODE(target.stat().st_mode)),
                                 ([0o600], 0o600))
                self.assertEqual(target.read_bytes(), b'private synthetic export')
                notice.assert_not_called()
                self.assertEqual(list(Path(folder).iterdir()), [target])

    def test_export_rejects_staged_hardlink_without_changing_existing_file(self):
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder, 'caskhead.zip')
            # Equal sizes: the link count alone must prevent publication.
            staged, notice, finish = self._stage_permissive_export(target, b'new file')
            previous = Path(folder, 'previous.zip')
            previous.write_bytes(b'previous')
            previous.chmod(0o640)
            staged.unlink()
            staged.hardlink_to(previous)
            finish()

            self.assertEqual(stat.S_IMODE(previous.stat().st_mode), 0o640)
            self.assertEqual(previous.read_bytes(), b'previous')
            self.assertEqual(list(Path(folder).iterdir()), [previous])
            notice.assert_called_once_with('Export not saved')

    def test_export_links_the_checked_inode_even_if_the_staged_path_changes(self):
        link = os.link
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder, 'caskhead.zip')
            staged, notice, finish = self._stage_permissive_export(target)
            original = staged.stat()

            def replace_path_and_link(source, destination, **kwargs):
                # Keep the checked inode linked while replacing its original pathname.
                staged.rename(staged.with_name('original'))
                staged.write_bytes(b'replacement')
                staged.chmod(0o644)
                return link(source, destination, **kwargs)

            with patch('linux.os.link', side_effect=replace_path_and_link):
                finish()

            self.assertTrue(os.path.samestat(target.stat(), original))
            self.assertEqual(stat.S_IMODE(target.stat().st_mode), 0o600)
            self.assertEqual(target.read_bytes(), b'private synthetic export')
            notice.assert_not_called()
            self.assertEqual(list(Path(folder).iterdir()), [target])

    def test_export_does_not_publish_if_chmod_fails_or_has_no_effect(self):
        for outcome in ('error', 'ineffective'):
            with self.subTest(outcome=outcome), tempfile.TemporaryDirectory() as folder:
                target = Path(folder, 'caskhead.zip')
                _, notice, finish = self._stage_permissive_export(target)
                error = PermissionError('synthetic staging chmod failure') if outcome == 'error' else None

                # Otherwise report success without changing the mode.
                with (patch('linux.os.fchmod', side_effect=error, return_value=None) as chmod,
                      patch('linux.os.link', wraps=os.link) as publish):
                    finish()

                chmod.assert_called_once()
                self.assertFalse(target.exists())
                publish.assert_not_called()
                notice.assert_called_once_with('Export not saved')
                self.assertEqual(list(Path(folder).iterdir()), [])

    @unittest.skipUnless(sys.platform == 'linux', 'Linux anonymous pipe descriptors')
    def test_launch_requires_one_record_on_a_live_anonymous_pipe(self):
        from linux import read_launch

        record = b'a' * 64 + b'\n'
        for data, closed in ((b'', False), (record[:4], False), (record + b'x', False),
                             (record, True), (record, False)):
            reader, writer = os.pipe()
            with os.fdopen(reader, 'rb') as source, os.fdopen(writer, 'wb', buffering=0) as sink:
                sink.write(data)
                if closed:
                    sink.close()
                if data == record and not closed:
                    self.assertEqual(read_launch(source.fileno(), 0), 'a' * 64)
                else:
                    with self.assertRaises(ValueError):
                        read_launch(source.fileno(), 0)

        with tempfile.TemporaryDirectory() as folder:
            fifo = Path(folder) / 'named'
            os.mkfifo(fifo)
            reader = os.open(fifo, os.O_RDONLY | os.O_NONBLOCK)
            with os.fdopen(reader, 'rb') as source, fifo.open('wb', buffering=0) as sink:
                fifo.unlink()
                sink.write(record)
                with self.assertRaises(ValueError):
                    read_launch(source.fileno(), 0)

    @unittest.skipUnless(sys.platform == 'linux', 'Linux packet-mode pipes')
    def test_oversized_launch_packet_is_not_truncated_to_a_valid_record(self):
        from linux import read_launch

        reader, writer = os.pipe2(os.O_DIRECT)
        with os.fdopen(reader, 'rb') as source, os.fdopen(writer, 'wb', buffering=0) as sink:
            sink.write(b'a' * 64 + b'\nextra')
            with self.assertRaises(ValueError):
                read_launch(source.fileno(), 0)

    def test_only_fixed_width_launch_record_is_accepted(self):
        self.assertEqual(launch_record(b'a' * 64 + b'\n'), 'a' * 64)
        for record in (b'', b'a' * 64, b'a' * 63 + b'\n', b'a' * 64 + b'\r\n',
                       b'G' * 64 + b'\n', b'a' * 64 + b'\nextra'):
            with self.assertRaises(ValueError):
                launch_record(record)


class PageZoom(unittest.TestCase):
    SHIFT, CAPS_LOCK, CTRL, ALT, NUM_LOCK, SUPER = (1 << bit for bit in range(6))

    def setUp(self):
        from linux import connect_page_zoom

        gdk = SimpleNamespace(ModifierType=SimpleNamespace(SHIFT_MASK=self.SHIFT, CONTROL_MASK=self.CTRL),
                              keyval_name=lambda keyval: keyval)
        gtk = SimpleNamespace(accelerator_get_default_mod_mask=lambda: self.SHIFT | self.CTRL | self.ALT | self.SUPER)
        window = Mock(spec_set=['connect'])
        # Only the zoom property is available: no navigation, reload or focus change.
        self.view = Mock(spec_set=['get_zoom_level', 'set_zoom_level'])
        self.level = 1.0
        self.view.get_zoom_level.side_effect = lambda: self.level
        self.view.set_zoom_level.side_effect = lambda level: setattr(self, 'level', level)
        connect_page_zoom(window, self.view, gdk, gtk)
        window.connect.assert_called_once()
        signal, self.on_key = window.connect.call_args.args
        self.assertEqual(signal, 'key-press-event')
        self.window = window

    def press(self, keyval, state=CTRL):
        return self.on_key(self.window, SimpleNamespace(keyval=keyval, state=state))

    def test_zoom_in_out_and_reset_accept_main_and_keypad_keys(self):
        for key, state, target in (
            ('equal', self.CTRL, 1.25),
            ('plus', self.CTRL | self.SHIFT, 1.5),
            ('minus', self.CTRL, 1.25),
            ('0', self.CTRL | self.SHIFT, 1.0),  # Some layouts need Shift for digit 0.
            ('KP_Add', self.CTRL | self.NUM_LOCK, 1.25),
            ('KP_Equal', self.CTRL, 1.5),
            ('KP_Subtract', self.CTRL | self.CAPS_LOCK, 1.25),
            ('KP_0', self.CTRL | self.NUM_LOCK, 1.0),
        ):
            with self.subTest(key=key):
                self.assertTrue(self.press(key, state))
                self.assertEqual(self.level, target)

    def test_page_zoom_reaches_200_percent_and_clamps_in_both_directions(self):
        for expected in (1.25, 1.5, 1.75, 2.0, 2.25, 2.5):
            self.assertTrue(self.press('equal'))
            self.assertEqual(self.level, expected)
        self.view.set_zoom_level.reset_mock()
        self.assertTrue(self.press('plus'))
        self.view.set_zoom_level.assert_not_called()
        for expected in (2.25, 2.0, 1.75, 1.5, 1.25, 1.0, 0.75, 0.5):
            self.assertTrue(self.press('minus'))
            self.assertEqual(self.level, expected)
        self.view.set_zoom_level.reset_mock()
        self.assertTrue(self.press('KP_Subtract'))
        self.view.set_zoom_level.assert_not_called()
        self.assertTrue(self.press('0'))
        self.assertEqual(self.level, 1.0)

    def test_other_keys_and_shortcuts_propagate_unchanged(self):
        for key, state in (
            ('plus', self.SHIFT), ('minus', 0), ('0', 0),
            ('equal', self.CTRL | self.ALT), ('minus', self.CTRL | self.SUPER),
            ('Tab', self.CTRL), ('c', self.CTRL), ('r', self.CTRL),
            ('KP_Insert', self.CTRL),  # Preserve Ctrl+Insert (copy).
        ):
            with self.subTest(key=key, state=state):
                self.assertFalse(self.press(key, state))
        self.view.get_zoom_level.assert_not_called()
        self.view.set_zoom_level.assert_not_called()


class CatalogPrint(unittest.TestCase):
    ORIGIN = 'http://127.0.0.1:4567'

    def setUp(self):
        from linux import CatalogPrint
        self.uri = self.ORIGIN + '/owner/print/0'
        self.view = Mock()
        self.view.get_uri.return_value = self.uri
        self.window = Mock()
        self.operation = Mock()
        self.handlers = {}
        self.operation.connect.side_effect = lambda name, fn: self.handlers.update({name: fn})
        self.operation.run_dialog.return_value = 'print'
        self.webkit = SimpleNamespace(PrintOperation=SimpleNamespace(new=Mock(return_value=self.operation)),
                                      PrintOperationResponse=SimpleNamespace(PRINT='print', CANCEL='cancel'))
        self.gdk = SimpleNamespace(ModifierType=SimpleNamespace(CONTROL_MASK=4), keyval_name=lambda key: key)
        self.dialog = Mock()
        self.gtk = SimpleNamespace(accelerator_get_default_mod_mask=lambda: 1 | 4 | 8 | 32,
                                   Window=SimpleNamespace(list_toplevels=lambda: [self.dialog, object()]),
                                   Dialog=Mock, ResponseType=SimpleNamespace(CANCEL=-6))
        self.notice = Mock()
        self.printer = CatalogPrint(self.ORIGIN, self.window, self.view, self.gdk, self.gtk,
                                    self.webkit, self.notice)

    def ready(self, uri=None, status=200, mime='text/html'):
        self.view.get_uri.return_value = uri or self.uri
        self.printer.started()
        self.printer.response(self.view.get_uri(), status, mime)
        self.printer.finished()

    def press(self, key='p', state=4):
        return self.printer.on_key(self.window, SimpleNamespace(keyval=key, state=state))

    def test_exact_canonical_catalog_and_successful_completed_response_only(self):
        for suffix in ('0', '1', '18446744073709551615'):
            self.ready(self.ORIGIN + '/owner/print/' + suffix)
            self.assertTrue(self.press())
            self.operation.run_dialog.assert_called_with(self.window)
            self.handlers['finished'](self.operation)
        for uri in (self.ORIGIN + '/owner/collection', self.ORIGIN + '/owner/print/00',
                    self.ORIGIN + '/owner/print/18446744073709551616',
                    self.ORIGIN + '/owner/print/1?x=1', self.ORIGIN + '/owner/print/1#x',
                    self.ORIGIN + '/owner/print/1/', 'http://localhost:4567/owner/print/1'):
            self.ready(uri)
            self.press()
            self.assertEqual(self.operation.run_dialog.call_count, 3, uri)
        for status, mime in ((401, 'text/html'), (409, 'text/html'), (413, 'text/html'),
                             (500, 'text/html'), (200, 'text/plain')):
            self.ready(status=status, mime=mime)
            self.press()
            self.assertEqual(self.operation.run_dialog.call_count, 3)

    def test_rejected_navigation_does_not_disable_the_visible_catalog(self):
        self.ready()
        self.assertFalse(self.printer.begin_navigation('https://example.invalid/owner/print/0'))
        self.press()
        self.operation.run_dialog.assert_called_once_with(self.window)

    def test_pending_failure_and_uri_changes_invalidate(self):
        self.ready()
        self.assertTrue(self.printer.begin_navigation(self.ORIGIN + '/owner/collection'))
        self.press()
        self.assertFalse(self.operation.run_dialog.called)
        self.ready()
        self.printer.started()
        self.printer.response(self.uri, 200, 'text/html')
        self.press()
        self.printer.failed()
        self.printer.finished()
        self.press()
        self.assertFalse(self.operation.run_dialog.called)
        self.ready()
        self.view.get_uri.return_value = self.ORIGIN + '/owner/collection'
        self.press()
        self.assertFalse(self.operation.run_dialog.called)

    def test_finished_document_must_match_the_successful_response(self):
        self.printer.started()
        self.printer.response(self.uri, 200, 'text/html')
        self.view.get_uri.return_value = self.ORIGIN + '/owner/print/1'
        self.printer.finished()
        self.assertTrue(self.press())
        self.operation.run_dialog.assert_not_called()

    def test_script_print_signal_is_suppressed(self):
        from linux import deny_page_print
        self.assertTrue(deny_page_print(self.view, self.operation))
        self.operation.run_dialog.assert_not_called()

    def test_lease_end_cancels_the_modal_print_loop(self):
        self.ready()

        def run(_parent):
            self.printer.close()
            self.dialog.response.assert_called_once_with(self.gtk.ResponseType.CANCEL)
            return 'cancel'

        self.operation.run_dialog.side_effect = run
        self.press()
        self.dialog.response.assert_called_once_with(self.gtk.ResponseType.CANCEL)
        self.assertIsNone(self.printer.operation)
        self.notice.assert_not_called()

    def test_key_filter_duplicates_cancel_errors_and_teardown(self):
        self.ready()
        for key, state in (('p', 0), ('p', 5), ('p', 12), ('x', 4)):
            self.assertFalse(self.press(key, state))
        self.assertTrue(self.press('P', 4))
        self.assertTrue(self.press())
        self.assertEqual(self.operation.run_dialog.call_count, 1)
        self.handlers['failed'](self.operation, Exception('private'))
        self.handlers['finished'](self.operation)
        self.notice.assert_called_once()
        self.operation.run_dialog.return_value = 'cancel'
        self.press()
        self.press()
        self.assertEqual(self.operation.run_dialog.call_count, 3)
        self.operation.run_dialog.side_effect = RuntimeError('private')
        self.press()
        self.assertEqual(self.notice.call_count, 2)
        self.operation.run_dialog.side_effect = None
        self.operation.run_dialog.return_value = 'print'
        self.press()
        self.printer.close()
        self.handlers['failed'](self.operation, Exception('private'))
        self.handlers['finished'](self.operation)
        self.press()
        self.assertEqual(self.notice.call_count, 2)
        self.assertEqual(self.operation.run_dialog.call_count, 5)


class ExportChooser(unittest.TestCase):
    """Exercise the real viewer callbacks with synthetic GTK and WebKit signals."""

    ORIGIN = 'http://127.0.0.1:4567'
    ACCEPT, CANCEL = -3, -6

    def setUp(self):
        self.window, self.view, self.context, self.chooser = Mock(), Mock(), Mock(), Mock()
        self.gtk = Mock(ResponseType=SimpleNamespace(ACCEPT=self.ACCEPT, CANCEL=self.CANCEL))
        self.gtk.init_check.return_value = (True, [])
        self.gtk.Window.return_value = self.window
        self.gtk.FileChooserNative.new.return_value = self.chooser
        self.gtk.accelerator_get_default_mod_mask.return_value = 4
        self.webkit = Mock()
        self.webkit.WebContext.new_ephemeral.return_value = self.context
        self.webkit.WebView.new_with_context.return_value = self.view
        self.glib_unix = Mock()
        self.modules = {'gi': Mock(), 'gi.repository': SimpleNamespace(
            Gtk=self.gtk, WebKit2=self.webkit, GLibUnix=self.glib_unix,
            GLib=Mock(IO_IN=1, IO_HUP=2, IO_ERR=4),
            Gdk=SimpleNamespace(ModifierType=SimpleNamespace(SHIFT_MASK=1)), Soup=Mock())}
        self.download = Mock()
        self.download.get_web_view.return_value = self.view
        self.download.get_request().get_uri.return_value = self.ORIGIN + '/owner/backup.zip'

    def handler(self, obj, signal):
        return next(call.args[1] for call in obj.connect.call_args_list if call.args[0] == signal)

    def run_viewer(self, scenario, expected_status=0):
        from linux import run

        def main_loop():
            self.window.destroy.side_effect = lambda: self.handler(self.window, 'destroy')(self.window)
            scenario(self.glib_unix.fd_add_full.call_args.args[-1])

        self.gtk.main.side_effect = main_loop
        with patch.dict(sys.modules, self.modules):
            self.assertEqual(run(self.ORIGIN, 'a' * 64), expected_status)

    def test_stalled_collection_exits_without_a_chooser_or_retry(self):
        def scenario(_parent_gone):
            manager = self.context.get_cookie_manager()
            manager.add_cookie.call_args.args[-1](manager, Mock())
            glib = self.modules['gi.repository'].GLib
            seconds, expire = glib.timeout_add_seconds.call_args.args
            self.assertEqual(seconds, 15)
            self.assertEqual(expire(), glib.SOURCE_REMOVE)
            self.view.load_uri.assert_called_once_with(self.ORIGIN + '/owner/collection')
            self.gtk.FileChooserNative.new.assert_not_called()
            self.window.destroy.assert_called_once_with()

        self.run_viewer(scenario, expected_status=1)

    def open_chooser(self):
        self.handler(self.context, 'download-started')(self.context, self.download)
        self.assertTrue(self.handler(self.download, 'decide-destination')(self.download, 'caskhead.zip'))
        self.chooser.show.assert_called_once()
        self.download.set_destination.assert_not_called()

    def respond(self, response):
        self.handler(self.chooser, 'response')(self.chooser, response)

    def test_lease_eof_closes_pending_chooser_without_input_or_write(self):
        def scenario(parent_gone):
            def end_lease():
                parent_gone()
                self.chooser.destroy.assert_called_once_with()
                self.download.cancel.assert_called_once_with()
                self.gtk.main_quit.assert_called_once_with()

            # If GTK enters a nested loop, deliver EOF inside it. Teardown must
            # close the chooser without waiting for that loop to return.
            self.chooser.run.side_effect = end_lease
            self.open_chooser()
            self.chooser.run.assert_not_called()
            self.chooser.destroy.assert_not_called()
            end_lease()
            self.respond(self.ACCEPT)  # A late response cannot choose a file.
            self.download.cancel.assert_called_once_with()
            self.chooser.get_filename.assert_not_called()
            self.download.set_destination.assert_not_called()

        with tempfile.TemporaryDirectory() as folder:
            self.chooser.get_filename.return_value = str(Path(folder, 'caskhead.zip'))
            self.run_viewer(scenario)
            self.assertEqual(list(Path(folder).iterdir()), [])

    def test_user_cancel_closes_chooser_without_selecting_a_path(self):
        def scenario(_parent_gone):
            self.open_chooser()
            self.respond(self.CANCEL)
            self.chooser.destroy.assert_called_once_with()
            self.chooser.get_filename.assert_not_called()
            self.download.cancel.assert_called_once_with()
            self.download.set_destination.assert_not_called()
            self.gtk.main_quit.assert_not_called()

        self.run_viewer(scenario)

    def test_user_accept_saves_only_after_download_finishes(self):
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder, 'caskhead.zip')

            def scenario(_parent_gone):
                self.chooser.get_filename.return_value = str(target)
                self.open_chooser()
                self.assertEqual(list(Path(folder).iterdir()), [])
                self.respond(self.ACCEPT)
                self.chooser.set_local_only.assert_called_once_with(True)
                self.chooser.set_modal.assert_called_once_with(True)
                self.chooser.set_current_name.assert_called_once_with('caskhead.zip')
                self.chooser.destroy.assert_called_once_with()
                self.download.cancel.assert_not_called()
                self.download.set_allow_overwrite.assert_called_once_with(False)
                self.download.set_destination.assert_called_once()
                staged = Path(unquote(urlsplit(self.download.set_destination.call_args.args[0]).path))
                self.assertNotEqual(staged, target)
                self.download.get_received_data_length.return_value = staged.write_bytes(b'synthetic export')
                self.assertFalse(target.exists())
                for call in self.download.connect.call_args_list:
                    if call.args[0] == 'finished':
                        call.args[1](self.download)
                self.assertEqual(target.read_bytes(), b'synthetic export')
                self.assertEqual(list(Path(folder).iterdir()), [target])

            self.run_viewer(scenario)

    def test_finished_download_dismisses_pending_chooser(self):
        def scenario(_parent_gone):
            self.open_chooser()
            self.handler(self.download, 'finished')(self.download)
            self.chooser.destroy.assert_called_once_with()
            self.respond(self.ACCEPT)
            self.chooser.get_filename.assert_not_called()
            self.download.set_destination.assert_not_called()
            self.gtk.main_quit.assert_not_called()

        self.run_viewer(scenario)


@unittest.skipUnless(os.environ.get('CASKHEAD_TEST_LINUX_HELPER'), 'requires real WebKit helper and display')
class WebKitSmoke(unittest.TestCase):
    def test_missing_launch_record_fails_with_writer_still_open(self):
        helper = os.environ['CASKHEAD_TEST_LINUX_HELPER']
        with http.server.HTTPServer(('127.0.0.1', 0), http.server.BaseHTTPRequestHandler) as app:
            with subprocess.Popen([helper], stdin=subprocess.PIPE, stdout=app.socket,
                                  stderr=subprocess.DEVNULL) as child:
                try:
                    self.assertEqual(child.wait(timeout=6), 1)
                finally:
                    if child.poll() is None:
                        child.kill()
                        child.wait(timeout=5)

    def test_stray_lease_byte_exits_without_renewal_or_replay(self):
        helper = os.environ['CASKHEAD_TEST_LINUX_HELPER']
        events = queue.Queue()
        credential = 'e' * 64
        cookie = 'caskhead_owner=' + credential

        class App(http.server.BaseHTTPRequestHandler):
            def respond(self, status, body=b'', content_type='text/html'):
                self.send_response(status)
                self.send_header('Content-Type', content_type)
                self.send_header('Cache-Control', 'no-store')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def do_GET(self):
                authenticated = self.headers.get('Cookie') == cookie
                if not authenticated:
                    events.put('unauthenticated request')
                    self.respond(403)
                elif self.path == '/owner/collection':
                    events.put('collection')
                    self.respond(200, b'<title>Synthetic collection</title><script src="/owner/test.js"></script>')
                elif self.path == '/owner/test.js':
                    events.put('script')
                    self.respond(200, b'fetch("/owner/confirm", {method: "POST", mode: "same-origin",'
                                 b' referrer: location.origin + "/", referrerPolicy: "same-origin",'
                                 b' body: "confirm=synthetic"}).then(() => fetch("/owner/checkpoint"));',
                                 'text/javascript')
                elif self.path == '/owner/checkpoint':
                    self.respond(200)
                    events.put('checkpoint')
                else:
                    events.put('unexpected GET')
                    self.respond(404)

            def do_POST(self):
                proof = (self.path == '/owner/confirm' and self.headers.get('Cookie') == cookie
                         and self.headers.get('Origin') == origin
                         and self.rfile.read(int(self.headers.get('Content-Length', '0'))) == b'confirm=synthetic')
                events.put('post' if proof else 'bad post proof')
                self.respond(204 if proof else 403)

            def log_message(self, *_):
                pass

        with http.server.ThreadingHTTPServer(('127.0.0.1', 0), App) as app:
            origin = f'http://127.0.0.1:{app.server_port}'
            thread = threading.Thread(target=app.serve_forever, daemon=True)
            thread.start()
            try:
                with subprocess.Popen([str(Path(helper))], stdin=subprocess.PIPE, stdout=app.socket) as process:
                    try:
                        process.stdin.write((credential + '\n').encode())
                        process.stdin.flush()
                        for event in ('collection', 'script', 'post', 'checkpoint'):
                            self.assertEqual(events.get(timeout=15), event)
                        # Keep the lease open: a byte is not a renewal or a new launch.
                        process.stdin.write(b'x')
                        process.stdin.flush()
                        self.assertEqual(process.wait(timeout=5), 0)
                        with self.assertRaises(queue.Empty):
                            events.get(timeout=1)
                    finally:
                        process.stdin.close()
                        if process.poll() is None:
                            process.kill()
                            process.wait()
            finally:
                app.shutdown()
                thread.join()

    def test_concurrent_windows_keep_separate_proofs_and_leases(self):
        first, survivor = secrets.token_hex(32), secrets.token_hex(32)
        self.assertTrue(first != survivor, 'synthetic proofs must differ')
        first_events, survivor_events = queue.Queue(), queue.Queue()
        first_exited = threading.Event()
        with self.concurrent_window_app(first, first_events) as first_app, \
                self.concurrent_window_app(survivor, survivor_events, first_exited) as survivor_app:
            self.assertNotEqual(first_app.server_port, survivor_app.server_port)
            with self.viewer(survivor_app, survivor, stderr=subprocess.DEVNULL) as live:
                with self.viewer(first_app, first, stderr=subprocess.DEVNULL):
                    for window, events in (('first', first_events), ('survivor', survivor_events)):
                        for expected in ('authenticated collection', 'authenticated script', 'page rendered'):
                            self.assertEqual(events.get(timeout=15), expected, window)
                    self.assertIsNone(live.poll(), 'survivor exited before the first lease ended')
                # The first helper has exited successfully; only now may the
                # survivor's page issue the follow-up authenticated request.
                first_exited.set()
                self.assertEqual(survivor_events.get(timeout=8), 'follow-up requested')
                self.assertEqual(survivor_events.get(timeout=8), 'response confirmed')
        for window, events in (('first', first_events), ('survivor', survivor_events)):
            with self.assertRaises(queue.Empty, msg=f'{window} listener saw an unexpected request or proof'):
                events.get_nowait()

    def concurrent_window_app(self, proof, events, first_exited=None):
        cookie = 'caskhead_owner=' + proof

        class App(http.server.BaseHTTPRequestHandler):
            timeout = 5

            def respond(self, status, body=b'', content_type='text/html'):
                self.send_response(status)
                self.send_header('Content-Type', content_type)
                self.send_header('Content-Security-Policy',
                                 "default-src 'none'; script-src 'self'; connect-src 'self'")
                self.send_header('Cache-Control', 'no-store')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def parse_request(self):
                if not super().parse_request():
                    events.put('invalid request')
                    return False
                if self.command != 'GET' or self.headers.get_all('Cookie') != [cookie]:
                    events.put('unexpected method or wrong owner proof')
                    self.respond(403)
                    return False
                return True

            def do_GET(self):
                if self.path == '/owner/collection':
                    events.put('authenticated collection')
                    self.respond(200, b'<!doctype html><title>Synthetic collection</title>'
                                 b'<script src="/owner/window.js"></script>')
                elif self.path == '/owner/window.js':
                    events.put('authenticated script')
                    self.respond(200, b'document.addEventListener("DOMContentLoaded", async () => {'
                                 b'  const ready = await fetch("/owner/window-ready");'
                                 b'  if (ready.status !== 200) return;'
                                 b'  const after = await fetch("/owner/window-follow-up");'
                                 b'  if (after.status === 204) await fetch("/owner/response-confirmed");'
                                 b'}, {once: true});', 'text/javascript')
                elif self.path == '/owner/window-ready':
                    if first_exited is None:
                        self.respond(204)
                        events.put('page rendered')
                    else:
                        events.put('page rendered')
                        if first_exited.wait(timeout=30):
                            self.respond(200)
                        else:
                            events.put('follow-up gate expired')
                            self.respond(504)
                elif (self.path in ('/owner/window-follow-up', '/owner/response-confirmed')
                      and first_exited is not None and first_exited.is_set()):
                    events.put('follow-up requested' if self.path == '/owner/window-follow-up'
                               else 'response confirmed')
                    self.respond(204)
                else:
                    events.put('unexpected request')
                    self.respond(404)

            def log_message(self, *_):
                pass

        return self.loopback_app(App, first_exited)

    def test_lease_eof_does_not_replay_interrupted_save_on_relaunch(self):
        first, fresh = secrets.token_hex(32), secrets.token_hex(32)
        self.assertTrue(first != fresh, 'synthetic proofs must differ')
        events = queue.Queue()
        with self.interrupted_save_app(first, fresh, events) as app:
            with self.viewer(app, first):
                self.assertEqual(events.get(timeout=15), 'first collection')
                self.assertEqual(events.get(timeout=8), 'POST received')
                self.assertEqual(events.get(timeout=5), 'save pending')
            # The first helper must exit with status 0 before the fixture can
            # send any reply. Keep that response held through the fresh launch.
            with self.viewer(app, fresh):
                self.assertEqual(events.get(timeout=15), 'fresh collection')
                self.assertEqual(events.get(timeout=8), 'fresh page ready')
        # Count requests through listener and handler teardown, not just up to
        # the ready marker; replay with an invalid or stale proof fails too.
        with self.assertRaises(queue.Empty, msg='unexpected request or expired POST hold'):
            events.get_nowait()

    @contextmanager
    def interrupted_save_app(self, first, fresh, events):
        first_cookie = 'caskhead_owner=' + first
        fresh_cookie = 'caskhead_owner=' + fresh
        payload = b'confirm=synthetic'
        release = threading.Event()

        class App(http.server.BaseHTTPRequestHandler):
            timeout = 5

            def respond(self, status, body=b'', content_type='text/html'):
                try:
                    self.send_response(status)
                    self.send_header('Content-Type', content_type)
                    self.send_header('Content-Security-Policy',
                                     "default-src 'none'; script-src 'self'; connect-src 'self'")
                    self.send_header('Cache-Control', 'no-store')
                    self.send_header('Content-Length', str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                except (BrokenPipeError, ConnectionResetError):
                    pass  # The viewer can cancel an outstanding request on exit.

            def do_GET(self):
                cookies = self.headers.get_all('Cookie')
                if self.path == '/owner/collection' and cookies == [first_cookie]:
                    events.put('first collection')
                    self.respond(200, b'<!doctype html><title>Synthetic collection</title>'
                                 b'<script src="/owner/save.js"></script>')
                elif self.path == '/owner/collection' and cookies == [fresh_cookie]:
                    events.put('fresh collection')
                    self.respond(200, b'<!doctype html><title>Fresh synthetic collection</title>'
                                 b'<script src="/owner/ready.js"></script>')
                elif self.path == '/owner/save.js' and cookies == [first_cookie]:
                    self.respond(200, b'fetch("/owner/confirm", {method: "POST", mode: "same-origin",'
                                 b' referrer: location.origin + "/", referrerPolicy: "same-origin",'
                                 b' body: "confirm=synthetic"});', 'text/javascript')
                elif self.path == '/owner/ready.js' and cookies == [fresh_cookie]:
                    self.respond(200, b'fetch("/owner/ready");', 'text/javascript')
                elif self.path == '/owner/ready' and cookies == [fresh_cookie]:
                    self.respond(204)
                    events.put('fresh page ready')
                else:
                    events.put('unexpected GET or wrong cookie')
                    self.respond(403)

            def do_POST(self):
                # Count every POST before authorization or body validation.
                events.put('POST received')
                if not (self.path == '/owner/confirm'
                        and self.headers.get_all('Cookie') == [first_cookie]
                        and self.headers.get_all('Origin') == [origin]
                        and self.headers.get_all('Content-Length') == [str(len(payload))]
                        and self.rfile.read(len(payload)) == payload):
                    events.put('invalid save request')
                    self.respond(403)
                    return
                events.put('save pending')
                # Do not send even response headers until both helpers exit.
                if release.wait(timeout=45):
                    self.respond(204)
                else:
                    events.put('POST hold expired')

            def log_message(self, *_):
                pass

        with self.loopback_app(App, release) as app:
            origin = f'http://127.0.0.1:{app.server_port}'
            yield app

    @contextmanager
    def loopback_app(self, handler, release=None):
        from select import select

        with http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler) as app:
            app.daemon_threads = False  # server_close joins all admitted requests.
            thread = threading.Thread(target=app.serve_forever)
            thread.start()
            try:
                yield app
            finally:
                if release is not None:
                    release.set()
                app.shutdown()
                thread.join(timeout=5)
                self.assertFalse(thread.is_alive(), 'fixture server did not stop')
                # A request opened just before the last exit could still be in
                # the accept queue. Drain without a sleep or a quiet-period wait.
                app.timeout = 0
                for _ in range(16):
                    if not select([app.socket], [], [], 0)[0]:
                        break
                    app.handle_request()
                else:
                    self.fail('fixture listener did not drain')

    def test_uses_private_cookie_and_does_not_follow_cross_origin_navigation(self):
        for destination in ('direct', 'redirect'):
            with self.subTest(destination=destination):
                self.try_navigation(destination)

    @contextmanager
    def viewer(self, app, proof, *, stderr=None):
        helper = os.environ['CASKHEAD_TEST_LINUX_HELPER']
        with subprocess.Popen([str(Path(helper))], stdin=subprocess.PIPE,
                              stdout=app.socket, stderr=stderr) as process:
            try:
                process.stdin.write((proof + '\n').encode())
                process.stdin.flush()
                yield process
                self.assertIsNone(process.poll(), 'viewer exited before lease EOF')
            finally:
                process.stdin.close()
                try:
                    status = process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)
                    raise
            self.assertEqual(status, 0, 'viewer did not exit cleanly after lease EOF')

    def test_early_navigation_while_collection_image_is_pending(self):
        proof = secrets.token_hex(32)
        cookie = 'caskhead_owner=' + proof
        events = queue.Queue()
        image_started = threading.Event()
        release_image = threading.Event()

        class App(http.server.BaseHTTPRequestHandler):
            timeout = 5  # Do not leave a handler blocked reading a request during shutdown.

            def do_GET(self):
                if self.headers.get_all('Cookie') != [cookie]:
                    events.put('wrong owner cookie')
                    self.send_error(401)
                    return
                if self.path == '/owner/image':
                    events.put('image pending')
                    image_started.set()
                    # Keep this request outstanding until the test has observed
                    # the next document, even if WebKit cancels the connection.
                    if not release_image.wait(timeout=20):
                        events.put('image wait expired')
                    return
                if self.path == '/owner/early.js':
                    if not image_started.wait(timeout=10):
                        events.put('image did not start')
                        self.send_error(500)
                        return
                    status, content_type = 200, 'text/javascript'
                    body = b'location.href = "/owner/collection/2";'
                elif self.path == '/owner/collection':
                    status, content_type = 408, 'text/html'
                    body = (b'<!doctype html><title>Collection recovery</title>'
                            b'<img src="/owner/image" alt="">'
                            b'<script src="/owner/early.js"></script>')
                elif self.path == '/owner/collection/2':
                    status, content_type = 200, 'text/html'
                    body = (b'<!doctype html><title>Next collection page</title>'
                            b'<script src="/owner/marker.js"></script>')
                elif self.path == '/owner/marker.js':
                    status, content_type = 200, 'text/javascript'
                    body = b'fetch("/owner/rendered");'
                elif self.path == '/owner/rendered':
                    events.put('next page rendered')
                    status, content_type, body = 204, 'text/plain', b''
                else:
                    events.put('unexpected request')
                    self.send_error(404)
                    return
                self.send_response(status)
                self.send_header('Content-Type', content_type)
                self.send_header('Content-Security-Policy',
                                 "default-src 'none'; img-src 'self'; script-src 'self'; connect-src 'self'")
                self.send_header('Cache-Control', 'no-store')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                try:
                    self.wfile.write(body)
                except (BrokenPipeError, ConnectionResetError):
                    pass  # Navigation may cancel an earlier response.

            def log_message(self, *_):
                pass

        with http.server.ThreadingHTTPServer(('127.0.0.1', 0), App) as app:
            # server_close joins request threads after the pending image is released.
            app.daemon_threads = False
            thread = threading.Thread(target=app.serve_forever)
            thread.start()
            try:
                with self.viewer(app, proof):
                    self.assertEqual(events.get(timeout=15), 'image pending')
                    self.assertEqual(events.get(timeout=10), 'next page rendered')
            finally:
                release_image.set()
                app.shutdown()
                thread.join()

    def test_relaunch_at_same_origin_isolates_storage_and_owner_cookie(self):
        events = queue.Queue()
        # The viewer disables HTML5 storage. A harmless, long-lived cookie
        # scoped to the document path tests the private jar without sending
        # the marker to the script or result endpoints.
        script = b'''
const seed = document.currentScript.dataset.phase === "seed";

let result = "marker-absent";
if (document.cookie !== "") {
    result = "unexpected-cookie";
} else if (seed) {
    const marker = "lease=synthetic-marker";
    document.cookie = marker + "; Path=/owner/collection; Max-Age=3600; SameSite=Strict";
    result = document.cookie === marker ? "marker-written" : "marker-not-written";
}
fetch("/owner/storage-result", {headers: {"X-Storage-Result": result}});
'''
        results = {'unexpected-cookie', 'marker-written', 'marker-not-written', 'marker-absent'}

        class App(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                if self.path not in ('/owner/collection', '/owner/storage.js', '/owner/storage-result'):
                    self.send_error(404)
                    return
                phase, expected_cookie = launch
                # Check the complete header list: a missing, old, additional,
                # or duplicate cookie must fail without printing header values.
                if self.headers.get_all('Cookie') != [expected_cookie]:
                    events.put('wrong owner cookie')
                    self.send_error(401)
                    return
                if self.path == '/owner/storage-result':
                    result = self.headers.get('X-Storage-Result')
                    events.put(result if result in results else 'invalid storage result')
                    self.send_response(204)
                    self.end_headers()
                    return
                self.send_response(200)
                if self.path == '/owner/collection':
                    self.send_header('Content-Type', 'text/html')
                    self.send_header('Content-Security-Policy', "default-src 'none'; script-src 'self'; connect-src 'self'")
                    body = ('<!doctype html><title>Synthetic collection</title>'
                            f'<script src="/owner/storage.js" data-phase="{phase}"></script>').encode()
                    events.put('collection')
                else:
                    self.send_header('Content-Type', 'text/javascript')
                    body = script
                self.send_header('Cache-Control', 'no-store')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        # Reuse the exact same app origin for both launches.
        with http.server.ThreadingHTTPServer(('127.0.0.1', 0), App) as app:
            threading.Thread(target=app.serve_forever, daemon=True).start()
            try:
                first, second = secrets.token_hex(32), secrets.token_hex(32)
                self.assertTrue(first != second, 'synthetic proofs must differ')
                for phase, proof, result in (('seed', first, 'marker-written'),
                                             ('probe', second, 'marker-absent')):
                    launch = phase, 'caskhead_owner=' + proof
                    with self.viewer(app, proof):
                        self.assertEqual(events.get(timeout=15), 'collection', phase)
                        self.assertEqual(events.get(timeout=8), result, phase)
            finally:
                app.shutdown()

    def try_navigation(self, destination):
        events = queue.Queue()
        unexpected = queue.Queue()
        credential = 'e' * 64
        cookie = 'caskhead_owner=' + credential

        class External(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                unexpected.put(True)
                self.send_error(403)

            def log_message(self, *_):
                pass

        class App(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                proof = (self.path == '/owner/confirm' and self.headers.get('Cookie') == cookie
                         and self.headers.get('Origin') == app_origin
                         and self.rfile.read(int(self.headers['Content-Length'])) == b'confirm=synthetic')
                self.send_response(204 if proof else 403)
                self.end_headers()
                events.put('confirmed' if proof else 'bad post proof')

            def do_GET(self):
                if self.headers.get('Cookie') != cookie:
                    events.put('missing proof')
                    self.send_error(401)
                    return
                if self.path == '/owner/next':
                    self.send_response(303)
                    self.send_header('Location', other_url)
                    self.end_headers()
                    events.put('redirect attempted')
                    return
                self.send_response(200)
                if self.path == '/owner/test.js':
                    self.send_header('Content-Type', 'text/javascript')
                    target = other_url if destination == 'direct' else '/owner/next'
                    body = ('fetch("/owner/again", {headers: { "X-Private": document.cookie === ""'
                            ' ? "empty" : "visible" }})'
                            '.then(() => fetch("/owner/confirm", { method: "POST", mode: "same-origin",'
                            ' referrer: location.origin + "/", referrerPolicy: "same-origin",'
                            ' headers: {"Content-Type": "application/x-www-form-urlencoded"},'
                            ' body: "confirm=synthetic" }))'
                            f'.then(() => {{ location.href = "{target}"; }});').encode()
                elif self.path == '/owner/again':
                    events.put('empty' if self.headers.get('X-Private') == 'empty' else 'cookie visibility failed')
                    body = b'ok'
                elif self.path == '/owner/collection':
                    self.send_header('Content-Type', 'text/html')
                    self.send_header('Content-Security-Policy', "default-src 'none'; script-src 'self'; connect-src 'self'")
                    body = b'<!doctype html><title>Synthetic collection</title><script src="/owner/test.js"></script>'
                    events.put('collection')
                else:
                    body = b''
                self.send_header('Cache-Control', 'no-store')
                self.send_header('Referrer-Policy', 'no-referrer')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        with http.server.ThreadingHTTPServer(('127.0.0.1', 0), External) as other, \
                http.server.ThreadingHTTPServer(('127.0.0.1', 0), App) as app:
            other_url = f'http://127.0.0.1:{other.server_port}/owner/escape'
            app_origin = f'http://127.0.0.1:{app.server_port}'
            for server in (other, app):
                threading.Thread(target=server.serve_forever, daemon=True).start()
            try:
                with self.viewer(app, credential):
                    self.assertEqual(events.get(timeout=15), 'collection')
                    self.assertEqual(events.get(timeout=8), 'empty')
                    self.assertEqual(events.get(timeout=5), 'confirmed')
                    if destination == 'redirect':
                        self.assertEqual(events.get(timeout=5), 'redirect attempted')
                    with self.assertRaises(queue.Empty):
                        unexpected.get(timeout=1)
            finally:
                for server in (other, app):
                    server.shutdown()

    def test_invalid_initial_collection_exits_with_live_lease(self):
        # If an invalid response is rendered as HTML, it tries to load this probe.
        body = b'<!doctype html><title>Synthetic collection</title><img src="/owner/startup-probe.png">'

        class App(http.server.BaseHTTPRequestHandler):
            timeout = 5  # Bound reads after accepting a connection.
            wbufsize = -1  # Send headers and probe body together.

            def parse_request(self):
                if not super().parse_request():
                    return False
                requests.append(self.command == 'GET' and self.path == '/owner/collection'
                                and self.headers.get_all('Cookie') == ['caskhead_owner=' + proof])
                return True

            def do_GET(self):
                nonlocal response_sent
                if requests != [True]:
                    self.send_error(403)
                    return
                self.send_response(status)
                self.send_header('Content-Type', mime)
                if extra_header:
                    self.send_header(*extra_header)
                self.send_header('Cache-Control', 'no-store')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                self.wfile.flush()
                response_sent = True

            def log_message(self, *_):
                pass

        for case, status, mime, extra_header in (
            ('wrong type', 200, 'text/plain', None),
            ('attachment', 200, 'text/html', ('Content-Disposition', 'attachment; filename="collection.html"')),
            ('unauthorized', 401, 'text/html', None),
            ('authentication challenge', 401, 'text/html', ('WWW-Authenticate', 'Basic realm="synthetic"')),
            ('redirect to itself', 302, 'text/html', ('Location', '/owner/collection')),
        ):
            with self.subTest(case=case):
                requests = []
                response_sent = False
                proof = secrets.token_hex(32)
                with http.server.HTTPServer(('127.0.0.1', 0), App) as app, \
                        subprocess.Popen([os.environ['CASKHEAD_TEST_LINUX_HELPER']],
                                         stdin=subprocess.PIPE, stdout=app.socket) as process:
                    try:
                        process.stdin.write((proof + '\n').encode())
                        process.stdin.flush()
                        app.timeout = 15
                        app.handle_request()
                        self.assertEqual(requests, [True], 'expected an authenticated collection GET')
                        self.assertTrue(response_sent, 'fixture did not send its invalid response')
                        # Do not close the lease to induce exit.
                        self.assertEqual(process.wait(timeout=5), 1, 'expected startup failure')
                        # A retry or probe may already be queued on the listener.
                        app.timeout = 0.2
                        app.handle_request()
                        self.assertEqual(requests, [True], 'unexpected retry or subresource request')
                    finally:
                        if process.poll() is None:
                            process.kill()

    def test_lease_eof_exits_during_stalled_initial_collection(self):
        proof = secrets.token_hex(32)
        requests = queue.Queue()
        release = threading.Event()

        class App(http.server.BaseHTTPRequestHandler):
            timeout = 5

            def parse_request(self):
                if not super().parse_request():
                    return False
                authenticated = (self.command == 'GET' and self.path == '/owner/collection'
                                 and self.headers.get_all('Cookie') == ['caskhead_owner=' + proof])
                requests.put(authenticated)
                # Do not send even response headers. Keep the connection open
                # until after the viewer exits so it cannot render the page.
                if not release.wait(timeout=10):
                    requests.put('fixture released the stalled request early')
                return False

            def log_message(self, *_):
                pass

        with http.server.ThreadingHTTPServer(('127.0.0.1', 0), App) as app:
            thread = threading.Thread(target=app.serve_forever, daemon=True)
            thread.start()
            try:
                with self.viewer(app, proof):
                    self.assertIs(requests.get(timeout=8), True, 'expected an authenticated collection GET')
                # viewer closes the pipe and requires status 0 within five seconds.
                # Also catch a retry or subresource already queued at exit.
                with self.assertRaises(queue.Empty, msg='unexpected follow-up request or early response release'):
                    requests.get(timeout=0.2)
            finally:
                release.set()
                app.shutdown()
                thread.join(timeout=1)


if __name__ == '__main__':
    unittest.main()
