#include "policy.h"

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#ifdef __APPLE__
#include <libproc.h>
#endif
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static bool lower_hex(char c) {
    return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
}

bool ch_valid_record(const char *record, size_t length) {
    if (length != CH_RECORD_BYTES || record[64] != '\n')
        return false;
    for (size_t i = 0; i < 64; ++i)
        if (!lower_hex(record[i]))
            return false;
    return true;
}

bool ch_prepare_lease(int fd) {
    struct stat info;
    if (fstat(fd, &info) == -1 || !S_ISFIFO(info.st_mode))
        return false;
#ifdef __APPLE__
    // fstat also reports S_IFIFO for filesystem nodes. Ask Darwin to prove
    // DTYPE_PIPE, including when a named FIFO has already been unlinked.
    struct pipe_fdinfo pipe_info;
    const int info_size = (int)sizeof pipe_info;
    if (proc_pidfdinfo(getpid(), fd, PROC_PIDFDPIPEINFO, &pipe_info, info_size) != info_size)
        return false;
#endif
    int flags = fcntl(fd, F_GETFL);
    return flags != -1 && (flags & O_ACCMODE) == O_RDONLY &&
           fcntl(fd, F_SETFD, FD_CLOEXEC) != -1 && fcntl(fd, F_SETFL, flags | O_NONBLOCK) != -1;
}

bool ch_lease_live(int fd) {
    struct pollfd lease = {.fd = fd, .events = POLLIN};
    int result;
    do {
        result = poll(&lease, 1, 0);
    } while (result < 0 && errno == EINTR);
    return fd >= 0 && result == 0;
}

static int64_t monotonic_millis(void) {
    struct timespec time;
    if (clock_gettime(CLOCK_MONOTONIC, &time) == -1)
        return -1;
    return (int64_t)time.tv_sec * 1000 + time.tv_nsec / 1000000;
}

bool ch_read_lease(int fd, char record[CH_RECORD_BYTES], int timeout_ms) {
    const int64_t started = monotonic_millis();
    if (started < 0 || timeout_ms <= 0)
        return false;
    const int64_t deadline = started + timeout_ms;
    size_t used = 0;
    while (used < CH_RECORD_BYTES) {
        const int64_t now = monotonic_millis();
        if (now < 0 || now >= deadline)
            return false;
        struct pollfd lease = {.fd = fd, .events = POLLIN};
        const int result = poll(&lease, 1, (int)(deadline - now));
        if (result < 0 && errno == EINTR)
            continue;
        if (result != 1 || lease.revents != POLLIN)
            return false;
        ssize_t count = read(fd, record + used, CH_RECORD_BYTES - used);
        if (count < 0 && (errno == EINTR || errno == EAGAIN))
            continue;
        if (count <= 0)
            return false;
        used += (size_t)count;
    }
    return ch_valid_record(record, used) && ch_lease_live(fd);
}

static bool is_listening(int fd) {
#ifdef __APPLE__
    // XNU sets SO_ACCEPTCONN on listen but doesn't expose it via getsockopt.
    // Require both the socket flag and TCP state from the same kernel snapshot.
    struct socket_fdinfo info;
    const int size = (int)sizeof info;
    if (proc_pidfdinfo(getpid(), fd, PROC_PIDFDSOCKETINFO, &info, size) != size)
        return false;
    return info.psi.soi_kind == SOCKINFO_TCP && (info.psi.soi_options & SO_ACCEPTCONN) &&
           info.psi.soi_proto.pri_tcp.tcpsi_state == TSI_S_LISTEN;
#else
    int listening = 0;
    socklen_t size = sizeof listening;
    return getsockopt(fd, SOL_SOCKET, SO_ACCEPTCONN, &listening, &size) == 0 &&
           size == sizeof listening && listening != 0;
#endif
}

uint16_t ch_loopback_port(const struct sockaddr_in *addr) {
    if (addr->sin_family != AF_INET || addr->sin_addr.s_addr != htonl(INADDR_LOOPBACK))
        return 0;
    return ntohs(addr->sin_port);
}

uint16_t ch_listener_port(int fd) {
    struct sockaddr_storage addr = {0};
    socklen_t length = sizeof addr;
    int type = 0;
    socklen_t size = sizeof type;
    if (getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &size) == -1 || type != SOCK_STREAM)
        return 0;
    if (size != sizeof type || !is_listening(fd) ||
        getsockname(fd, (struct sockaddr *)&addr, &length) == -1 || addr.ss_family != AF_INET ||
        length != sizeof(struct sockaddr_in))
        return 0;
    struct sockaddr_in ipv4;
    memcpy(&ipv4, &addr, sizeof ipv4);
    const uint16_t port = ch_loopback_port(&ipv4);
    if (!port || fcntl(fd, F_SETFD, FD_CLOEXEC) == -1)
        return 0;
    return port;
}

static bool path_character(char c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
           (c >= '0' && c <= '9') || c == '.' || c == '_' || c == '-';
}

bool ch_app_url(const char *origin, const char *url) {
    if (!url || !origin)
        return false;
    const size_t origin_length = strlen(origin);
    if (strncmp(url, origin, origin_length) != 0)
        return false;
    const char *path = url + origin_length;
    if (strncmp(path, "/owner", 6) != 0)
        return false;
    path += 6;
    while (*path == '/') {
        const char *segment = ++path;
        if (*path == '\0' || *path == '#')
            break;  // optional final slash
        while (path_character(*path))
            ++path;
        const size_t size = (size_t)(path - segment);
        if (size == 0 || (size == 1 && *segment == '.') ||
            (size == 2 && segment[0] == '.' && segment[1] == '.'))
            return false;
    }
    return *path == '\0' || (*path == '#' && strpbrk(path, "\r\n\t") == NULL);
}

CHBootstrapAction ch_bootstrap_action(bool already_allowed, bool main_frame, bool exact_collection,
                                      bool get, bool download) {
    if (!main_frame)
        return CHBootstrapCancel;
    return !already_allowed && exact_collection && get && !download ? CHBootstrapAllow : CHBootstrapFail;
}

static void skip_ows(const char **value) {
    while (**value == ' ' || **value == '\t')
        ++*value;
}

static bool ascii_word(const char **value, const char *expected) {
    while (*expected) {
        char c = **value;
        if (c >= 'A' && c <= 'Z')
            c = (char)(c + ('a' - 'A'));
        if (c != *expected++)
            return false;
        ++*value;
    }
    return true;
}

bool ch_bootstrap_response(long status, const char *content_type) {
    if ((status != 200 && status != 408 && status != 409 && status != 500) || !content_type)
        return false;
    const char *value = content_type;
    skip_ows(&value);
    if (!ascii_word(&value, "text/html"))
        return false;
    skip_ows(&value);
    if (!*value)
        return true;
    if (*value++ != ';')
        return false;
    skip_ows(&value);
    if (!ascii_word(&value, "charset"))
        return false;
    skip_ows(&value);
    if (*value++ != '=')
        return false;
    skip_ows(&value);
    bool quoted = *value == '"';
    if (quoted)
        ++value;
    if (!ascii_word(&value, "utf-8"))
        return false;
    if (quoted && *value++ != '"')
        return false;
    skip_ows(&value);
    return *value == '\0';
}

bool ch_flight_return(const char *origin, const char *current, const char *previous) {
    if (!previous || !ch_app_url(origin, current))
        return false;
    const char *path = current + strlen(origin);
    const char prefix[] = "/owner/flights/";
    if (strncmp(path, prefix, sizeof prefix - 1) != 0)
        return false;
    const char *id = path + sizeof prefix - 1;
    for (size_t i = 0; i < 32; ++i)
        if (!lower_hex(id[i]))
            return false;
    const char *suffix = id + 32;
    return (strcmp(suffix, "/sheet") == 0 || strcmp(suffix, "/results") == 0) &&
           strlen(previous) == (size_t)(suffix - current) &&
           memcmp(previous, current, (size_t)(suffix - current)) == 0;
}

bool ch_proxy_destination(uint16_t app_port, const uint8_t *address, size_t length,
                          uint8_t type, uint16_t port) {
    const uint8_t numeric[] = {127, 0, 0, 1};
    const char literal[] = "127.0.0.1";
    return app_port != 0 && port == app_port &&
           ((type == 1 && length == sizeof numeric && memcmp(address, numeric, length) == 0) ||
            (type == 3 && length == sizeof literal - 1 && memcmp(address, literal, length) == 0));
}

bool ch_proxy_request_line(const uint8_t *line, size_t length) {
    const char suffix[] = " HTTP/1.1\r\n";
    if (length > CH_MAX_REQUEST_LINE || length < sizeof suffix + 6 ||
        memchr(line, '\0', length) || memchr(line, '#', length) ||
        memcmp(line + length - (sizeof suffix - 1), suffix, sizeof suffix - 1) != 0)
        return false;
    size_t method;
    if (memcmp(line, "GET ", 4) == 0)
        method = 4;
    else if (memcmp(line, "POST ", 5) == 0)
        method = 5;
    else
        return false;
    char target[CH_MAX_REQUEST_LINE];
    const size_t target_length = length - (sizeof suffix - 1) - method;
    memcpy(target, line + method, target_length);
    target[target_length] = '\0';
    return ch_app_url("", target);
}

bool ch_proxy_admit(atomic_int *access, const uint8_t *line, size_t length) {
    if (atomic_load(access) == CHProxyOwner)
        return ch_proxy_request_line(line, length);
    // The WK redirect notification is not a veto. Consume the allowance before
    // forwarding any bytes, even when WebKit repeats the identical URL.
    const char collection[] = "GET /owner/collection HTTP/1.1\r\n";
    int expected = CHProxyCollection;
    return length == sizeof collection - 1 && memcmp(line, collection, length) == 0 &&
           atomic_compare_exchange_strong(access, &expected, CHProxyClosed);
}

int ch_page_zoom_percent(int current_percent, CHPageZoomAction action) {
    enum { minimum = 50, maximum = 200, step = 25 };
    if (current_percent < minimum)
        current_percent = minimum;
    if (current_percent > maximum)
        current_percent = maximum;
    switch (action) {
    case CHPageZoomIn:
        return current_percent < maximum - step ? current_percent + step : maximum;
    case CHPageZoomOut:
        return current_percent > minimum + step ? current_percent - step : minimum;
    case CHPageZoomReset:
        return CH_PAGE_ZOOM_DEFAULT_PERCENT;
    }
    return current_percent;
}
