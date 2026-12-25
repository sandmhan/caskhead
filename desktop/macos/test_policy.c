/* Synthetic viewer policy tests; run without Foundation or a graphical session. */
#include "policy.h"

#include <arpa/inet.h>
#include <assert.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>

static const char record[] = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n";

static void test_record(void) {
    for (size_t n = 0; n < sizeof record; ++n)
        assert(ch_valid_record(record, n) == (n == 65));
    char mutated[sizeof record];
    memcpy(mutated, record, sizeof record);
    mutated[0] = 'G';
    assert(!ch_valid_record(mutated, 65));
    mutated[0] = '\0';
    assert(!ch_valid_record(mutated, 65));
    memcpy(mutated, record, sizeof record);
    mutated[64] = '\r';
    assert(!ch_valid_record(mutated, 65));
}

static void test_lease(void) {
    int lease[2];
    assert(pipe(lease) == 0);
    assert(ch_prepare_lease(lease[0]));
    assert((fcntl(lease[0], F_GETFD) & FD_CLOEXEC) != 0);
    assert(!ch_prepare_lease(lease[1]));
    assert(!ch_prepare_lease(-1));
    int regular = open("/dev/null", O_RDONLY);
    assert(regular >= 0);
    assert(!ch_prepare_lease(regular));
    close(regular);
#ifdef __APPLE__
    const char *tmp = getenv("TMPDIR");
    char folder[1024], path[1050];
    int n = snprintf(folder, sizeof folder, "%s/caskhead-fifo.XXXXXX", tmp ? tmp : "/tmp");
    assert(n > 0 && (size_t)n < sizeof folder && mkdtemp(folder));
    snprintf(path, sizeof path, "%s/lease", folder);
    assert(mkfifo(path, 0600) == 0);
    const int named = open(path, O_RDONLY | O_NONBLOCK);
    assert(named >= 0 && !ch_prepare_lease(named));
    assert(unlink(path) == 0 && !ch_prepare_lease(named));
    close(named);
    assert(rmdir(folder) == 0);
#endif

    char buf[CH_RECORD_BYTES];
    assert(write(lease[1], record, 32) == 32);
    assert(write(lease[1], record + 32, 33) == 33);
    assert(ch_read_lease(lease[0], buf, 200));
    assert(memcmp(buf, record, sizeof buf) == 0);
    assert(ch_lease_live(lease[0]));
    close(lease[1]);
    assert(!ch_lease_live(lease[0]));
    close(lease[0]);

    assert(pipe(lease) == 0);
    assert(ch_prepare_lease(lease[0]));
    assert(write(lease[1], record, sizeof record) == sizeof record);
    assert(!ch_read_lease(lease[0], buf, 200));
    close(lease[0]);
    close(lease[1]);

    assert(pipe(lease) == 0);
    assert(ch_prepare_lease(lease[0]));
    assert(write(lease[1], record, 65) == 65);
    close(lease[1]);
    assert(!ch_read_lease(lease[0], buf, 200));
    close(lease[0]);
}

static void test_listener(void) {
    const int fd = socket(AF_INET, SOCK_STREAM, 0);
    assert(fd >= 0);
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    assert(bind(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
    assert(ch_listener_port(fd) == 0);
    assert(listen(fd, 1) == 0);
    socklen_t len = sizeof addr;
    assert(getsockname(fd, (struct sockaddr *)&addr, &len) == 0);
    assert(len == sizeof addr && addr.sin_family == AF_INET && addr.sin_port != 0);
    assert(addr.sin_addr.s_addr == htonl(INADDR_LOOPBACK));
    assert(ch_listener_port(fd) == ntohs(addr.sin_port));
    assert((fcntl(fd, F_GETFD) & FD_CLOEXEC) != 0);
    // An accepted stream has the same local endpoint but is not a listener.
    const int client = socket(AF_INET, SOCK_STREAM, 0);
    assert(client >= 0 && connect(client, (struct sockaddr *)&addr, sizeof addr) == 0);
    const int peer = accept(fd, NULL, NULL);
    assert(peer >= 0 && ch_listener_port(peer) == 0);
    assert(ch_listener_port(client) == 0);
    assert(ch_listener_port(fd) == ntohs(addr.sin_port));
    close(peer);
    close(client);
    close(fd);

    // Exercise the address gate without opening a listener on every interface.
    assert(ch_loopback_port(&addr) == ntohs(addr.sin_port));
    addr.sin_addr.s_addr = htonl(INADDR_ANY);
    assert(ch_loopback_port(&addr) == 0);
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK + 1);
    assert(ch_loopback_port(&addr) == 0);
}

static void test_navigation(void) {
    const char *origin = "http://127.0.0.1:4567";
    const char *allowed[] = {"/owner", "/owner/", "/owner/collection/2#pages", "/owner/collection.css"};
    const char *denied[] = {"/owners", "/outside", "/owner?q=local", "/owner/../outside", "/owner/./next",
                            "/owner/%2e%2e/outside", "/owner/%2foutside", "/owner//next", "/owner\\outside",
                            "/owner/x\nnext", "@other.invalid/owner", "/owner/a%00"};
    char uri[128];
    for (size_t i = 0; i < sizeof allowed / sizeof *allowed; ++i) {
        snprintf(uri, sizeof uri, "%s%s", origin, allowed[i]);
        assert(ch_app_url(origin, uri));
    }
    for (size_t i = 0; i < sizeof denied / sizeof *denied; ++i) {
        snprintf(uri, sizeof uri, "%s%s", origin, denied[i]);
        assert(!ch_app_url(origin, uri));
    }
    assert(!ch_app_url(origin, "http://127.0.0.1:4568/owner"));
    assert(!ch_app_url(origin, "http://localhost:4567/owner"));
    assert(!ch_app_url(origin, "https://127.0.0.1:4567/owner"));
    assert(!ch_app_url(origin, "file:///owner"));
    assert(!ch_app_url(origin, "data:text/html,owner"));
    assert(!ch_app_url(origin, "blob:http://127.0.0.1:4567/owner"));
    const char *host = "http://127.0.0.1:4567/owner/flights/abababababababababababababababab";
    snprintf(uri, sizeof uri, "%s/sheet", host);
    assert(ch_flight_return(origin, uri, host));
    assert(!ch_flight_return(origin, uri, "http://127.0.0.1:4567/owner/new"));
    snprintf(uri, sizeof uri, "%s/results#page", host);
    assert(!ch_flight_return(origin, uri, host));
}

static void test_bootstrap_action(void) {
    // Already allowed, main frame, exact collection URL, GET, download.
    assert(ch_bootstrap_action(false, true, true, true, false) == CHBootstrapAllow);
    // Reject a second main-frame action even if it repeats the original request.
    assert(ch_bootstrap_action(true, true, true, true, false) == CHBootstrapFail);
    assert(ch_bootstrap_action(true, true, false, true, false) == CHBootstrapFail);
    assert(ch_bootstrap_action(false, true, false, true, false) == CHBootstrapFail);
    assert(ch_bootstrap_action(false, true, true, false, false) == CHBootstrapFail);
    assert(ch_bootstrap_action(false, true, true, true, true) == CHBootstrapFail);
    // A non-main-frame action never uses the allowance or ends startup.
    assert(ch_bootstrap_action(false, false, true, true, false) == CHBootstrapCancel);
    assert(ch_bootstrap_action(true, false, true, true, false) == CHBootstrapCancel);
}

static void test_bootstrap_response(void) {
    const long allowed[] = {200, 408, 409, 500};
    const char *html[] = {"text/html", " TEXT/HTML\t", "text/html; charset=utf-8",
                          "\tText/Html ;\tCHARSET = \"UTF-8\" \t"};
    for (size_t i = 0; i < sizeof allowed / sizeof *allowed; ++i)
        for (size_t j = 0; j < sizeof html / sizeof *html; ++j)
            assert(ch_bootstrap_response(allowed[i], html[j]));
    const long denied[] = {0, 199, 201, 204, 301, 302, 400, 401, 403, 404, 410, 499, 501};
    for (size_t i = 0; i < sizeof denied / sizeof *denied; ++i)
        assert(!ch_bootstrap_response(denied[i], "text/html"));
    const char *invalid[] = {NULL, "", " ", "text/plain", "application/xhtml+xml", "text/htmlx",
                             "text /html", "text/html, text/html", "text/html\r\nX: y",
                             "text/html;", "text/html; charset=latin1", "text/html; charset=",
                             "text/html; charset=utf-8; charset=utf-8", "text/html; foo=bar",
                             "text/html; charset=utf-8, text/plain", "text/html; charset=\"utf-8",
                             "text/html; charset=utf-8 extra", "text/html; charset=utf-8\n"};
    for (size_t i = 0; i < sizeof invalid / sizeof *invalid; ++i)
        for (size_t j = 0; j < sizeof allowed / sizeof *allowed; ++j)
            assert(!ch_bootstrap_response(allowed[j], invalid[i]));
}

static void test_proxy_destination(void) {
    uint8_t address[] = {127, 0, 0, 1};
    assert(ch_proxy_destination(4567, address, 4, 1, 4567));
    assert(ch_proxy_destination(4567, (const uint8_t *)"127.0.0.1", 9, 3, 4567));
    assert(!ch_proxy_destination(4567, address, 4, 1, 4568));
    assert(!ch_proxy_destination(4567, address, 4, 4, 4567));
    address[3] = 2;
    assert(!ch_proxy_destination(4567, address, 4, 1, 4567));
    assert(!ch_proxy_destination(4567, (const uint8_t *)"localhost", 9, 3, 4567));
    assert(!ch_proxy_destination(4567, (const uint8_t *)"127.0.0.1", 8, 3, 4567));
}

static void test_proxy_request_line(void) {
    const char *allowed[] = {"GET /owner/collection HTTP/1.1\r\n", "POST /owner/new HTTP/1.1\r\n"};
    const char *denied[] = {"GET /outside HTTP/1.1\r\n", "GET /owner/../outside HTTP/1.1\r\n",
                            "GET /owner?a=b HTTP/1.1\r\n", "GET /owner#draft HTTP/1.1\r\n",
                            "GET http://127.0.0.1/owner HTTP/1.1\r\n", "CONNECT 127.0.0.1:80 HTTP/1.1\r\n",
                            "GET  /owner HTTP/1.1\r\n", "GET /owner HTTP/1.1\n",
                            "GET /owner HTTP/1.1\r\nGET /outside HTTP/1.1\r\n", "PRI * HTTP/2.0\r\n"};
    for (size_t i = 0; i < sizeof allowed / sizeof *allowed; ++i)
        assert(ch_proxy_request_line((const uint8_t *)allowed[i], strlen(allowed[i])));
    for (size_t i = 0; i < sizeof denied / sizeof *denied; ++i)
        assert(!ch_proxy_request_line((const uint8_t *)denied[i], strlen(denied[i])));
    const uint8_t nul[] = "GET /owner\0/outside HTTP/1.1\r\n";
    assert(!ch_proxy_request_line(nul, sizeof nul - 1));
}

static void test_proxy_startup(void) {
    const uint8_t collection[] = "GET /owner/collection HTTP/1.1\r\n";
    const uint8_t target[] = "GET /owner/redirect-target HTTP/1.1\r\n";
    const uint8_t post[] = "POST /owner/collection HTTP/1.1\r\n";
    const uint8_t outside[] = "GET /outside HTTP/1.1\r\n";
    atomic_int access;
    atomic_init(&access, CHProxyClosed);
    assert(!ch_proxy_admit(&access, collection, sizeof collection - 1));
    for (int phase = 0; phase < 2; ++phase) {
        atomic_store(&access, CHProxyCollection);
        assert(!ch_proxy_admit(&access, target, sizeof target - 1));
        assert(!ch_proxy_admit(&access, post, sizeof post - 1));
        assert(ch_proxy_admit(&access, collection, sizeof collection - 1));
        // Neither a self-redirect nor a new owner URL gets a second request.
        assert(!ch_proxy_admit(&access, collection, sizeof collection - 1));
        assert(!ch_proxy_admit(&access, target, sizeof target - 1));
    }
    atomic_store(&access, CHProxyOwner);
    assert(ch_proxy_admit(&access, target, sizeof target - 1));
    assert(ch_proxy_admit(&access, post, sizeof post - 1));
    assert(!ch_proxy_admit(&access, outside, sizeof outside - 1));
}

static void test_page_zoom(void) {
    int percent = CH_PAGE_ZOOM_DEFAULT_PERCENT;
    assert(percent == 100);
    const int larger[] = {125, 150, 175, 200, 200};
    for (size_t i = 0; i < sizeof larger / sizeof *larger; ++i) {
        percent = ch_page_zoom_percent(percent, CHPageZoomIn);
        assert(percent == larger[i]);
    }
    assert(ch_page_zoom_percent(percent, CHPageZoomReset) == 100);

    const int smaller[] = {175, 150, 125, 100, 75, 50, 50};
    for (size_t i = 0; i < sizeof smaller / sizeof *smaller; ++i) {
        percent = ch_page_zoom_percent(percent, CHPageZoomOut);
        assert(percent == smaller[i]);
    }
    assert(ch_page_zoom_percent(percent, CHPageZoomReset) == 100);
    assert(ch_page_zoom_percent(100, CHPageZoomReset) == 100);
    assert(ch_page_zoom_percent(190, CHPageZoomIn) == 200);
    assert(ch_page_zoom_percent(60, CHPageZoomOut) == 50);
}

int main(void) {
    test_record();
    test_lease();
    test_listener();
    test_navigation();
    test_bootstrap_action();
    test_bootstrap_response();
    test_proxy_destination();
    test_proxy_request_line();
    test_proxy_startup();
    test_page_zoom();
    puts("macOS helper policy: ten groups passed");
}
