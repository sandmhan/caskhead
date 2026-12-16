"""Run on a logged-in macOS GUI session with CASKHEAD_TEST_MACOS_HELPER set.

Uses only throwaway loopback listeners and synthetic launch data. No real collection.
"""
import errno
import http.client
import http.server
import os
from pathlib import Path
import queue
import socket
import subprocess
import tempfile
import threading
import time
import unittest
from contextlib import contextmanager


HELPER = os.environ.get('CASKHEAD_TEST_MACOS_HELPER')
RECORD = b'e' * 64 + b'\n'
COOKIE = 'caskhead_owner=' + RECORD[:-1].decode()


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
def listener(handler):
    with http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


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

    def test_unexpected_probe_status_exits_without_sending_cookie(self):
        requests = queue.Queue()

        class App(QuietHandler):
            def do_GET(self):
                requests.put((self.path, self.headers.get('Cookie') is not None))
                self.reply(body=b'<title>Unexpected probe response</title>', headers=[('Content-Type', 'text/html')])

        with listener(App) as app:
            with subprocess.Popen([HELPER], stdin=subprocess.PIPE, stdout=app.socket) as child:
                try:
                    child.stdin.write(RECORD)
                    child.stdin.flush()
                    self.assertEqual(requests.get(timeout=20), ('/owner/collection', False))
                    # Leave the lease open: only the bad probe should end the viewer.
                    self.assertNotEqual(child.wait(timeout=5), 0)
                    self.assertTrue(requests.empty(), 'unexpected request after a rejected probe')
                finally:
                    if child.poll() is None:
                        child.kill()
                        child.wait()

    def test_unexpected_authenticated_collection_response_exits_without_retry(self):
        cases = {
            'wrong MIME': [('Content-Type', 'text/plain')],
            'attachment': [('Content-Type', 'text/html'), ('Content-Disposition', 'attachment')],
        }
        for defect, headers in cases.items():
            with self.subTest(defect=defect):
                self.exercise_unexpected_authenticated_response(headers)

    def exercise_unexpected_authenticated_response(self, headers):
        requests, response_sent = queue.Queue(), queue.Queue()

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
                    self.reply(body=b'<title>Rejected collection</title><script src="/owner/unexpected.js"></script>',
                               headers=headers)
                    response_sent.put(time.monotonic())
                else:
                    self.reply(403)

        with listener(App) as app:
            launched_at = time.monotonic()
            with subprocess.Popen([HELPER], stdin=subprocess.PIPE, stdout=app.socket,
                                  stderr=subprocess.DEVNULL) as child:
                try:
                    child.stdin.write(RECORD)
                    child.stdin.flush()
                    try:
                        deadline = response_sent.get(timeout=20) + 5
                    except queue.Empty:
                        self.fail('authenticated collection response was not sent')
                    self.assertEqual(requests.get_nowait(), 'probe')
                    self.assertEqual(requests.get_nowait(), 'authenticated collection')
                    # Don't mistake the 15s startup watchdog for rejection by response policy.
                    self.assertLess(deadline, launched_at + 15,
                                    'startup was too slow to distinguish rejection from the watchdog')
                    # Keep the lease open across both the exit check and the no-retry check.
                    try:
                        status = child.wait(timeout=max(0, deadline - time.monotonic()))
                    except subprocess.TimeoutExpired:
                        self.fail('viewer did not exit within 5s of the rejected response')
                    self.assertEqual(status, 1, 'expected a startup failure, not a normal close or crash')
                    with self.assertRaises(queue.Empty, msg='unexpected request after the authenticated load'):
                        requests.get(timeout=1)
                finally:
                    if child.poll() is None:
                        child.kill()
                        child.wait()

    def test_isolated_window_cookie_post_redirect_and_eof(self):
        for navigation in ('direct', 'redirect'):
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
                    # Deliberately no fixture CSP, to check the helper itself. The redirect
                    # target uses the same cookie domain but a different port.
                    target = outside if navigation == 'direct' else '/owner/go'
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
