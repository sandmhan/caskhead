"""Run on a logged-in macOS GUI session with CASKHEAD_TEST_MACOS_HELPER set.

Uses only throwaway loopback listeners and synthetic launch data. No real collection.
"""
import errno
import http.client
import http.server
import os
from pathlib import Path
import queue
from select import select
import socket
import subprocess
import tempfile
import threading
import time
import unittest
from contextlib import ExitStack, contextmanager


HELPER = os.environ.get('CASKHEAD_TEST_MACOS_HELPER')
RECORD = b'e' * 64 + b'\n'
COOKIE = 'caskhead_owner=' + RECORD[:-1].decode()
RECOVERY_STATUSES = (408, 409, 500)


class QuietHandler(http.server.BaseHTTPRequestHandler):
    # Match the Rust listener's HTTP version and one-request lifetime.
    protocol_version = 'HTTP/1.1'

    def log_message(self, *_):
        pass

    def reply(self, status=200, body=b'', headers=()):
        self.send_response(status)
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Connection', 'close')
        self.close_connection = True
        self.send_header('Cache-Control', 'no-store')
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)


@contextmanager
def listener(handler, *, drain_requests=False):
    with http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler) as server:
        server.daemon_threads = not drain_requests
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()
            if drain_requests:
                # The viewers are gone. Check any queued connections before
                # server_close joins the handlers and the caller checks its log.
                server.timeout = 0
                for _ in range(16):
                    if not select([server.socket], [], [], 0)[0]:
                        break
                    server.handle_request()
                else:
                    raise AssertionError('fixture listener did not drain')


def concurrent_window_app(record, requests, peer_exited=None):
    cookie = 'caskhead_owner=' + record[:-1].decode()
    html = b'''<!doctype html><title>Synthetic concurrent window</title>
    <script>addEventListener('load', async () => {
        const ready = await fetch('/owner/window-ready');
        // Only the survivor gets permission to continue, after its peer exits.
        if (ready.status !== 200) return;
        const after = await fetch('/owner/after-peer-eof');
        if (after.status === 204) await fetch('/owner/response-confirmed');
    }, {once: true});</script>'''

    class App(QuietHandler):
        timeout = 5
        wbufsize = 4096

        def parse_request(self):
            parsed = super().parse_request()
            self.kind = 'unexpected request'
            if parsed and self.command == 'GET':
                cookies = self.headers.get_all('Cookie', ())
                if self.path == '/owner/collection' and not cookies:
                    self.kind = 'probe'
                elif cookies == [cookie]:
                    if self.path == '/owner/collection':
                        self.kind = 'authenticated collection'
                    elif self.path == '/owner/window-ready':
                        self.kind = 'document ready'
                    elif peer_exited is not None and peer_exited.is_set():
                        self.kind = {'/owner/after-peer-eof': 'after peer EOF',
                                     '/owner/response-confirmed': 'response confirmed'}.get(self.path, self.kind)
            # Never queue a raw path, cookie or header, including on rejection.
            requests.put(self.kind)
            return parsed

        def do_GET(self):
            if self.kind == 'probe':
                self.reply(401, body=b'<title>No lease</title>', headers=[('Content-Type', 'text/html')])
            elif self.kind == 'authenticated collection':
                self.reply(body=html, headers=[('Content-Type', 'text/html')])
            elif self.kind == 'document ready':
                if peer_exited is None:
                    self.reply(204)
                else:
                    # The page cannot continue until the test observes its peer exit.
                    self.reply(200 if peer_exited.wait(timeout=30) else 503)
            elif self.kind in ('after peer EOF', 'response confirmed'):
                self.reply(204)
            else:
                self.reply(403)

    return App


@unittest.skipUnless(HELPER, 'requires a built macOS helper and a logged-in graphical session')
class Viewer(unittest.TestCase):
    def test_launch_without_the_exact_descriptors_or_record_fails(self):
        with socket.socket() as sock, tempfile.TemporaryFile() as file:
            sock.bind(('127.0.0.1', 0))
            sock.listen()
            file.write(RECORD)
            file.seek(0)
            cases = [dict(stdin=file, stdout=sock), dict(stdin=subprocess.PIPE, stdout=subprocess.PIPE),
                     dict(stdin=subprocess.PIPE, stdout=sock), dict(stdin=subprocess.PIPE, stdout=sock)]
            for i, descriptors in enumerate(cases):
                with self.subTest(case=i):
                    args = [HELPER, 'unexpected'] if i == 3 else [HELPER]
                    with subprocess.Popen(args, bufsize=0, **descriptors) as child:
                        try:
                            if child.stdin:
                                try:
                                    child.stdin.write(b'!' * 65 if i == 2 else RECORD)
                                except BrokenPipeError:
                                    pass
                            # Leave the pipe open, so validation cannot depend on EOF.
                            self.assertNotEqual(child.wait(timeout=5), 0)
                        except subprocess.TimeoutExpired:
                            child.kill()
                            child.wait()
                            raise

    def test_child_reserves_the_port_until_lease_ends(self):
        with socket.socket() as sock:
            sock.bind(('127.0.0.1', 0))
            sock.listen()
            address = sock.getsockname()
            with subprocess.Popen([HELPER], stdin=subprocess.PIPE, stdout=sock) as child:
                try:
                    sock.close()
                    with socket.socket() as replacement:
                        with self.assertRaises(OSError) as failure:
                            replacement.bind(address)
                        self.assertEqual(failure.exception.errno, errno.EADDRINUSE)
                    child.stdin.write(RECORD)
                    child.stdin.flush()
                finally:
                    child.stdin.close()
                    try:
                        child.wait(timeout=5)  # EOF can race initial record validation; either status is safe.
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait()
                        raise
            with socket.socket() as replacement:
                replacement.bind(address)

    def test_lease_eof_during_authenticated_collection_exits_without_retry(self):
        requests = queue.Queue()
        release_stall = threading.Event()

        class App(QuietHandler):
            def parse_request(self):
                if not super().parse_request():
                    return False
                self.kind = 'unexpected request'
                if self.command == 'GET' and self.path == '/owner/collection':
                    cookies = self.headers.get_all('Cookie', ())
                    if not cookies:
                        self.kind = 'probe'
                    elif cookies == [COOKIE]:
                        self.kind = 'authenticated collection'
                requests.put(self.kind)
                return True

            def do_GET(self):
                if self.kind == 'probe':
                    self.reply(401, body=b'<title>No lease</title>', headers=[('Content-Type', 'text/html')])
                elif self.kind == 'authenticated collection':
                    # Keep the connection open without sending even response headers.
                    self.close_connection = True
                    release_stall.wait(timeout=20)
                else:
                    self.reply(403)

        with listener(App) as app:
            launched_at = time.monotonic()
            child = subprocess.Popen([HELPER], stdin=subprocess.PIPE, stdout=app.socket,
                                     stderr=subprocess.DEVNULL)
            try:
                with child.stdin as lease:
                    lease.write(RECORD)
                    lease.flush()
                    for expected in ('probe', 'authenticated collection'):
                        try:
                            self.assertEqual(requests.get(timeout=20), expected)
                        except queue.Empty:
                            self.fail(f'viewer did not send the {expected} request')
                    self.assertIsNone(child.poll(), 'viewer exited before lease EOF')
                    deadline = time.monotonic() + 5
                    self.assertLess(deadline, launched_at + 15,
                                    'startup was too slow to distinguish lease EOF from the watchdog')
                # The lease is closed, but the authenticated response is still stalled.
                try:
                    status = child.wait(timeout=max(0, deadline - time.monotonic()))
                except subprocess.TimeoutExpired:
                    self.fail('viewer did not exit within 5s of lease EOF')
                self.assertEqual(status, 0, 'lease EOF should end startup cleanly')
                with self.assertRaises(queue.Empty, msg='unexpected request after the authenticated load'):
                    requests.get(timeout=1)
            finally:
                release_stall.set()
                if child.poll() is None:
                    child.kill()
                    child.wait(timeout=5)

    def test_interrupted_post_is_not_replayed_by_fresh_launch(self):
        requests = queue.Queue()
        release_post = threading.Event()
        stall_expired = threading.Event()
        fresh_record = b'f' * 64 + b'\n'
        fresh_cookie = 'caskhead_owner=' + fresh_record[:-1].decode()

        class App(QuietHandler):
            timeout = 5

            def do_GET(self):
                cookies = self.headers.get_all('Cookie', ())
                if self.path == '/owner/collection' and not cookies:
                    requests.put('probe')
                    self.reply(401, body=b'<title>No lease</title>',
                               headers=[('Content-Type', 'text/html')])
                elif self.path == '/owner/collection' and cookies == [COOKIE]:
                    requests.put('first collection')
                    # This document makes exactly one write and never retries it.
                    self.reply(body=b'''<!doctype html><title>First collection</title>
                        <script>fetch('/owner/save', {method: 'POST', body: 'synthetic=save'});</script>''',
                               headers=[('Content-Type', 'text/html')])
                elif self.path == '/owner/collection' and cookies == [fresh_cookie]:
                    requests.put('fresh collection')
                    # This document only reports that it actually ran.
                    self.reply(body=b'''<!doctype html><title>Fresh collection</title>
                        <script>fetch('/owner/ready');</script>''',
                               headers=[('Content-Type', 'text/html')])
                elif self.path == '/owner/ready' and cookies == [fresh_cookie]:
                    requests.put('fresh document ready')
                    self.reply(204)
                else:
                    requests.put('unexpected GET')
                    self.reply(403)

            def do_POST(self):
                requests.put('POST received')
                valid = (self.path == '/owner/save' and self.headers.get_all('Cookie', ()) == [COOKIE]
                         and self.headers.get_all('Origin', ()) == [origin]
                         and self.headers.get_all('Content-Length', ()) == [str(len(b'synthetic=save'))]
                         and self.rfile.read(len(b'synthetic=save')) == b'synthetic=save')
                requests.put('save pending' if valid else 'unexpected POST')
                if valid:
                    # No headers or body until both leases have ended. The save may have committed.
                    self.close_connection = True
                    if release_post.wait(timeout=90):
                        try:
                            self.reply(204)
                        except OSError:
                            pass  # The interrupted viewer normally closes its connection.
                    else:
                        stall_expired.set()
                else:
                    self.reply(403)

        def expect(event):
            try:
                observed = requests.get(timeout=10)
            except queue.Empty:
                self.fail(f'did not observe {event}')
            self.assertEqual(observed, event, 'unexpected synthetic request')

        with listener(App, drain_requests=True) as app:
            origin = f'http://127.0.0.1:{app.server_port}'
            first = second = None
            try:
                launched_at = time.monotonic()
                first = subprocess.Popen([HELPER], stdin=subprocess.PIPE, stdout=app.socket,
                                         stderr=subprocess.DEVNULL)
                first.stdin.write(RECORD)
                first.stdin.flush()
                for event in ('probe', 'first collection', 'POST received', 'save pending'):
                    expect(event)
                self.assertIsNone(first.poll(), 'viewer exited before interruption')
                deadline = time.monotonic() + 5
                self.assertLess(deadline, launched_at + 15,
                                'startup was too slow to distinguish lease EOF from the watchdog')
                first.stdin.close()
                try:
                    status = first.wait(timeout=max(0, deadline - time.monotonic()))
                except subprocess.TimeoutExpired:
                    self.fail('viewer did not exit while the POST response was held')
                self.assertEqual(status, 0, 'lease EOF should close the viewer cleanly')
                self.assertFalse(release_post.is_set())
                self.assertFalse(stall_expired.is_set(), 'POST hold expired before the first lease ended')

                second = subprocess.Popen([HELPER], stdin=subprocess.PIPE, stdout=app.socket,
                                          stderr=subprocess.DEVNULL)
                second.stdin.write(fresh_record)
                second.stdin.flush()
                for event in ('probe', 'fresh collection', 'fresh document ready'):
                    expect(event)
                self.assertIsNone(second.poll(), 'fresh viewer exited before lease EOF')
                second.stdin.close()
                self.assertEqual(second.wait(timeout=5), 0, 'fresh lease did not close cleanly')
                self.assertFalse(release_post.is_set())
            finally:
                release_post.set()
                for child in (first, second):
                    if child is not None:
                        if child.stdin and not child.stdin.closed:
                            child.stdin.close()
                        if child.poll() is None:
                            child.kill()
                            child.wait(timeout=5)
        self.assertFalse(stall_expired.is_set(), 'POST hold expired before the test completed')
        with self.assertRaises(queue.Empty, msg='unexpected request or replayed POST'):
            requests.get_nowait()

    def test_simultaneous_windows_isolate_proofs_and_survive_peer_eof(self):
        first_requests, survivor_requests = queue.Queue(), queue.Queue()
        peer_exited = threading.Event()
        survivor_record = b'f' * 64 + b'\n'

        def expect(requests, event, deadline):
            try:
                observed = requests.get(timeout=max(0, deadline - time.monotonic()))
            except queue.Empty:
                self.fail(f'did not observe {event}')
            self.assertEqual(observed, event)

        def reap(child):
            try:
                if child.poll() is None:
                    child.kill()
                child.wait(timeout=5)
            finally:
                child.stdin.close()

        first_app = concurrent_window_app(RECORD, first_requests)
        survivor_app = concurrent_window_app(survivor_record, survivor_requests, peer_exited)
        with ExitStack() as cleanup:
            first_listener = cleanup.enter_context(listener(first_app, drain_requests=True))
            survivor_listener = cleanup.enter_context(listener(survivor_app, drain_requests=True))
            self.assertNotEqual(first_listener.server_port, survivor_listener.server_port)
            cleanup.callback(peer_exited.set)  # Unblock a held handler on failure, after reaping the children.

            def launch(app, record):
                child = subprocess.Popen([HELPER], stdin=subprocess.PIPE, stdout=app.socket,
                                         stderr=subprocess.DEVNULL, bufsize=0)
                cleanup.callback(reap, child)
                child.stdin.write(record)
                return child

            deadline = time.monotonic() + 20
            first = launch(first_listener, RECORD)
            survivor = launch(survivor_listener, survivor_record)
            for requests in (first_requests, survivor_requests):
                for event in ('probe', 'authenticated collection', 'document ready'):
                    expect(requests, event, deadline)
            self.assertIsNone(first.poll(), 'first window exited before both pages rendered')
            self.assertIsNone(survivor.poll(), 'surviving window exited before both pages rendered')

            first.stdin.close()
            self.assertEqual(first.wait(timeout=5), 0, 'first lease EOF did not close its window cleanly')
            self.assertIsNone(survivor.poll(), 'first lease EOF closed the other window')
            peer_exited.set()
            deadline = time.monotonic() + 10
            expect(survivor_requests, 'after peer EOF', deadline)
            expect(survivor_requests, 'response confirmed', deadline)
            self.assertIsNone(survivor.poll(), 'surviving window exited before its own lease EOF')
            survivor.stdin.close()
            self.assertEqual(survivor.wait(timeout=5), 0, 'surviving lease EOF did not close its window cleanly')

        # Check both logs after the listeners drain; an extra request, even one
        # rejected for a wrong or duplicate proof, must fail the test.
        for requests in (first_requests, survivor_requests):
            with self.assertRaises(queue.Empty, msg='unexpected request to a window listener'):
                requests.get_nowait()

    def test_unexpected_probe_status_exits_without_sending_cookie(self):
        self.exercise_startup_response('probe', 200, [('Content-Type', 'text/html')])

    def test_unexpected_authenticated_collection_response_exits_without_retry(self):
        attachment = [('Content-Type', 'text/html'), ('Content-Disposition', 'attachment')]
        cases = (
            ('wrong MIME', 200, [('Content-Type', 'text/plain')]),
            ('attachment', 200, attachment),
            ('attachment', 409, attachment),
            ('combined types', 409, [('Content-Type', 'text/html, text/plain')]),
            ('wrong charset', 500, [('Content-Type', 'text/html; charset=iso-8859-1')]),
        )
        for defect, status, headers in cases:
            with self.subTest(defect=defect, status=status):
                self.exercise_startup_response('authenticated collection', status, headers)

    def test_authenticated_recovery_collection_renders_and_navigates_without_retry(self):
        for status in RECOVERY_STATUSES:
            with self.subTest(status=status):
                self.exercise_startup_response(
                    'authenticated collection', status, [('Content-Type', 'text/html; charset=utf-8')],
                    recovers=True)

    def test_authenticated_recovery_requires_declared_html(self):
        for status in RECOVERY_STATUSES:
            for defect, headers in (('missing type', []),
                                    ('wrong type', [('Content-Type', 'text/plain; charset=utf-8')])):
                with self.subTest(status=status, defect=defect):
                    self.exercise_startup_response('authenticated collection', status, headers)

    def test_disallowed_authenticated_startup_status_exits_without_retry(self):
        for status in (401, 404, 503):
            with self.subTest(status=status):
                self.exercise_startup_response(
                    'authenticated collection', status, [('Content-Type', 'text/html; charset=utf-8')])

    def test_startup_redirect_exits_without_follow_or_retry(self):
        # Both targets pass ordinary owner-path checks. Neither may be followed during startup.
        for phase in ('probe', 'authenticated collection'):
            for location in ('/owner/redirect-target', '/owner/collection'):
                with self.subTest(phase=phase, location=location):
                    self.exercise_startup_response(
                        phase, 302, [('Content-Type', 'text/html'), ('Location', location)])

    def exercise_startup_response(self, phase, http_status, headers, *, recovers=False):
        requests, response_sent = queue.Queue(), queue.Queue()
        expected = ('probe',) if phase == 'probe' else ('probe', 'authenticated collection')
        if recovers:
            expected += ('next owner document', 'next owner document rendered')
            # Give WK time to deliver didFinishNavigation after load. Activate
            # the link once, with no reload or retry if navigation is blocked.
            body = b'''<!doctype html><title>Synthetic startup recovery</title>
            <a id="continue" href="/owner/after-recovery">Continue</a>
            <script>addEventListener('load', () => {
                setTimeout(() => document.getElementById('continue').click(), 500);
            }, {once: true});</script>'''
        else:
            body = (b'<!doctype html><title>Rejected startup response</title>'
                    b'<script src="/owner/unexpected.js"></script>')

        class App(QuietHandler):
            timeout = 5
            # Flush these small responses together; the viewer may close after reading headers.
            wbufsize = 4096

            def parse_request(self):
                if not super().parse_request():
                    return False
                self.kind = 'unexpected request'
                if self.command == 'GET':
                    cookies = self.headers.get_all('Cookie', ())
                    if self.path == '/owner/collection' and not cookies:
                        self.kind = 'probe'
                    elif cookies == [COOKIE]:
                        self.kind = {'/owner/collection': 'authenticated collection',
                                     '/owner/after-recovery': 'next owner document',
                                     '/owner/recovery-rendered': 'next owner document rendered'}.get(
                                         self.path, self.kind)
                # Keep even failing request diagnostics free of paths, headers and proof.
                requests.put(self.kind)
                return True

            def do_GET(self):
                if self.kind == phase:
                    self.reply(http_status, body=body, headers=headers)
                    self.wfile.flush()
                    response_sent.put(time.monotonic())
                elif self.kind == 'probe':
                    self.reply(401, body=b'<title>No lease</title>', headers=[('Content-Type', 'text/html')])
                elif recovers and self.kind == 'next owner document':
                    # Only a script in the next HTML document sends the marker.
                    self.reply(body=b'<!doctype html><title>Synthetic next page</title>'
                               b'<script>addEventListener("load", () => fetch("/owner/recovery-rendered"));</script>',
                               headers=[('Content-Type', 'text/html; charset=utf-8')])
                elif recovers and self.kind == 'next owner document rendered':
                    self.reply(204)
                else:
                    self.reply(403)

        with listener(App) as app:
            launched_at = time.monotonic()
            deadline = launched_at + 20
            with subprocess.Popen([HELPER], stdin=subprocess.PIPE, stdout=app.socket,
                                  stderr=subprocess.DEVNULL) as child:
                try:
                    child.stdin.write(RECORD)
                    child.stdin.flush()
                    try:
                        sent_at = response_sent.get(timeout=max(0, deadline - time.monotonic()))
                    except queue.Empty:
                        self.fail(f'{phase} response was not sent')
                    if not recovers:
                        deadline = sent_at + 5
                        # Don't mistake the 15s startup watchdog for rejection by response policy.
                        self.assertLess(deadline, launched_at + 15,
                                        'startup was too slow to distinguish rejection from the watchdog')
                    for event in expected:
                        try:
                            observed = requests.get(timeout=max(0, deadline - time.monotonic()))
                        except queue.Empty:
                            self.fail(f'did not observe {event}')
                        self.assertEqual(observed, event)
                    if not recovers:
                        try:
                            status = child.wait(timeout=max(0, deadline - time.monotonic()))
                        except subprocess.TimeoutExpired:
                            self.fail('viewer did not exit within 5s of the rejected response')
                        self.assertEqual(status, 1, 'expected a startup failure, not a normal close or crash')
                    # Keep the lease open throughout the no-retry observation.
                    with self.assertRaises(queue.Empty, msg='unexpected request after the expected startup sequence'):
                        requests.get(timeout=1)
                    if recovers:
                        self.assertIsNone(child.poll(), 'viewer must stay open until lease EOF')
                        child.stdin.close()
                        self.assertEqual(child.wait(timeout=5), 0, 'lease EOF did not close the viewer cleanly')
                finally:
                    if child.poll() is None:
                        child.kill()
                        child.wait(timeout=5)

    def test_isolated_window_cookie_post_redirect_and_eof(self):
        for navigation in ('direct', 'redirect', 'owner redirect'):
            with self.subTest(navigation=navigation):
                self.exercise_window(navigation)

    def exercise_window(self, navigation):
        expected, escaped = queue.Queue(), queue.Queue()

        class Other(QuietHandler):
            def do_GET(self):
                escaped.put('another loopback origin received an HTTP request')
                self.reply()

        class App(QuietHandler):
            def do_POST(self):
                proof = (self.path == '/owner/confirm' and self.headers.get('Cookie') == COOKIE
                         and self.headers.get('Origin') == origin
                         and self.rfile.read(int(self.headers['Content-Length'])) == b'confirm=synthetic')
                self.reply(204 if proof else 403)
                expected.put('post' if proof else 'POST proof mismatch')

            def do_GET(self):
                if not self.path.startswith('/owner/'):
                    escaped.put('non-owner path received an HTTP request')
                    self.reply(403)
                    return
                if self.path == '/owner/collection' and not self.headers.get('Cookie'):
                    expected.put('cookieless collection probe')
                    self.reply(401, body=b'<title>No lease</title>', headers=[('Content-Type', 'text/html')])
                    return
                if self.headers.get('Cookie') != COOKIE:
                    expected.put('missing cookie')
                    self.reply(403)
                    return
                if self.path == '/owner/collection':
                    expected.put('collection')
                    self.reply(body=b'<title>Synthetic collection</title><script src="/owner/test.js"></script>',
                               headers=[('Content-Type', 'text/html')])
                elif self.path == '/owner/test.js':
                    # Deliberately no fixture CSP, to check the helper itself. The blocked
                    # origin uses the same cookie domain but a different port.
                    target = {'direct': outside, 'redirect': '/owner/go',
                              'owner redirect': '/owner/continue'}[navigation]
                    js = f'''
                    (async () => {{
                        await fetch('/owner/cookie', {{headers: {{'X-Visible': document.cookie ? 'visible' : 'empty'}}}});
                        await fetch('/owner/confirm', {{method: 'POST', body: 'confirm=synthetic'}});
                        async function blocked(path) {{
                            try {{ await fetch(path); return 'unexpected'; }} catch {{ return 'blocked'; }}
                        }}
                        const verdict = (await blocked('{outside}')) + ',' + (await blocked('/owner/resource'))
                            + ',' + (await blocked('/outside')) + ',' + (await blocked('/owner/resource-outside'));
                        await fetch('/owner/checkpoint', {{headers: {{'X-Verdict': verdict}}}});
                        location.href = '{target}';
                    }})();'''
                    self.reply(body=js.encode(), headers=[('Content-Type', 'text/javascript')])
                elif self.path in ('/owner/go', '/owner/resource'):
                    if self.path == '/owner/go':
                        expected.put('navigation redirect')
                    self.reply(303, headers=[('Location', outside)])
                elif self.path == '/owner/resource-outside':
                    self.reply(303, headers=[('Location', '/outside')])
                elif self.path == '/owner/continue':
                    self.reply(303, headers=[('Location', '/owner/collection/2')])
                elif self.path == '/owner/collection/2':
                    # A document script, not just a request for the redirect target,
                    # confirms the ready viewer displayed the next owner page.
                    self.reply(body=b'<script>fetch("/owner/arrived")</script>',
                               headers=[('Content-Type', 'text/html')])
                elif self.path == '/owner/arrived':
                    expected.put('redirected owner page rendered')
                    self.reply(204)
                elif self.path == '/owner/cookie':
                    expected.put('empty' if self.headers.get_all('X-Visible') == ['empty'] else 'cookie check failed')
                    self.reply()
                elif self.path == '/owner/checkpoint':
                    verdict = 'blocked,blocked,blocked,blocked'
                    expected.put(verdict if self.headers.get_all('X-Verdict') == [verdict] else 'unexpected verdict')
                    self.reply()
                else:
                    self.reply(404)

        with listener(Other) as other, listener(App) as app:
            outside = f'http://127.0.0.1:{other.server_port}/owner/escape'
            origin = f'http://127.0.0.1:{app.server_port}'
            with subprocess.Popen([str(Path(HELPER))], stdin=subprocess.PIPE, stdout=app.socket) as child:
                try:
                    child.stdin.write(RECORD)
                    child.stdin.flush()
                    for event in ('cookieless collection probe', 'collection', 'empty', 'post',
                                  'blocked,blocked,blocked,blocked'):
                        # Report the mismatch without echoing synthetic header contents.
                        self.assertTrue(expected.get(timeout=20) == event, 'unexpected synthetic browser event')
                    if navigation == 'redirect':
                        self.assertEqual(expected.get(timeout=8), 'navigation redirect')
                    elif navigation == 'owner redirect':
                        self.assertEqual(expected.get(timeout=8), 'redirected owner page rendered')
                    with self.assertRaises(queue.Empty):
                        escaped.get(timeout=1)
                    # A different client, even locally, gets no launcher cookie or grant.
                    client = http.client.HTTPConnection('127.0.0.1', app.server_port, timeout=2)
                    try:
                        client.request('GET', '/owner/collection')
                        self.assertEqual(client.getresponse().status, 401)
                    finally:
                        client.close()
                    if navigation == 'direct':
                        # A byte after provisioning ends the window rather than renewing it.
                        child.stdin.write(b'x')
                        child.stdin.flush()
                        self.assertEqual(child.wait(timeout=5), 0)
                finally:
                    child.stdin.close()
                    try:
                        self.assertEqual(child.wait(timeout=5), 0)
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait()
                        raise


if __name__ == '__main__':
    unittest.main()
