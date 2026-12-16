#import "proxy.h"
#import "policy.h"
#import <dispatch/dispatch.h>

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

static const char proxy_user[] = "caskhead";
enum { PASSWORD_SIZE = 32, HANDSHAKE_MS = 5000, MAX_TUNNELS = 16, CHUNK_SIZE = 16384 };

static struct sockaddr_in loopback(uint16_t port) {
    return (struct sockaddr_in){.sin_len = sizeof(struct sockaddr_in), .sin_family = AF_INET,
                               .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
}

static BOOL configureSocket(int fd) {
    const int flags = fcntl(fd, F_GETFL);
    const int yes = 1;
    return flags != -1 && fcntl(fd, F_SETFL, flags | O_NONBLOCK) != -1 &&
           fcntl(fd, F_SETFD, FD_CLOEXEC) != -1 &&
           setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof yes) == 0;
}

static int64_t nowMillis(void) {
    struct timespec time;
    if (clock_gettime(CLOCK_MONOTONIC, &time) == -1)
        return -1;
    return (int64_t)time.tv_sec * 1000 + time.tv_nsec / 1000000;
}

static BOOL waitFD(int fd, short events, int64_t deadline) {
    for (;;) {
        const int64_t now = nowMillis();
        if (now < 0 || deadline <= now)
            return NO;
        struct pollfd pfd = {.fd = fd, .events = events};
        int count = poll(&pfd, 1, (int)(deadline - now));
        if (count < 0 && errno == EINTR)
            continue;
        return count == 1 && (pfd.revents & events) != 0;
    }
}

static BOOL exchange(int fd, uint8_t *bytes, size_t length, BOOL writing, int64_t deadline) {
    while (length) {
        if (!waitFD(fd, writing ? POLLOUT : POLLIN, deadline))
            return NO;
        ssize_t count = writing ? send(fd, bytes, length, 0) : recv(fd, bytes, length, 0);
        if (count < 0 && (errno == EINTR || errno == EAGAIN))
            continue;
        if (count <= 0)
            return NO;
        bytes += count;
        length -= (size_t)count;
    }
    return YES;
}

static BOOL authenticate(int client, const char *password, int64_t deadline) {
    uint8_t buf[255];
    if (!exchange(client, buf, 2, NO, deadline) || buf[0] != 5 || buf[1] == 0)
        return NO;
    uint8_t length = buf[1];
    if (!exchange(client, buf, length, NO, deadline))
        return NO;
    uint8_t method[] = {5, memchr(buf, 2, length) ? 2 : 255};
    if (!exchange(client, method, sizeof method, YES, deadline) || method[1] != 2)
        return NO;
    if (!exchange(client, buf, 2, NO, deadline) || buf[0] != 1 || buf[1] == 0)
        return NO;
    length = buf[1];
    if (!exchange(client, buf, length, NO, deadline))
        return NO;
    BOOL userOK = length == sizeof proxy_user - 1 && memcmp(buf, proxy_user, length) == 0;
    if (!exchange(client, buf, 1, NO, deadline) || buf[0] != PASSWORD_SIZE ||
        !exchange(client, buf, PASSWORD_SIZE, NO, deadline))
        return NO;
    unsigned difference = 0;
    for (size_t i = 0; i < PASSWORD_SIZE; ++i)
        difference |= (unsigned)(buf[i] ^ (uint8_t)password[i]);
    uint8_t result[] = {1, userOK && difference == 0 ? 0 : 1};
    return exchange(client, result, sizeof result, YES, deadline) && result[1] == 0;
}

static BOOL allowedConnect(int client, uint16_t port, int64_t deadline) {
    uint8_t header[4], address[255], targetPort[2];
    if (!exchange(client, header, sizeof header, NO, deadline) ||
        header[0] != 5 || header[1] != 1 || header[2] != 0)
        return NO;  // CONNECT only (no BIND or UDP ASSOCIATE)
    uint8_t length = 4;
    if (header[3] == 3) {
        if (!exchange(client, &length, 1, NO, deadline) || length != 9)
            return NO;
    } else if (header[3] != 1) {
        return NO;
    }
    return exchange(client, address, length, NO, deadline) &&
           exchange(client, targetPort, sizeof targetPort, NO, deadline) &&
           ch_proxy_destination(port, address, length, header[3],
                                (uint16_t)((targetPort[0] << 8) | targetPort[1]));
}

static int connectApp(uint16_t port, int64_t deadline) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == -1)
        return -1;
    if (configureSocket(fd)) {
        const struct sockaddr_in addr = loopback(port);
        if (connect(fd, (const struct sockaddr *)&addr, sizeof addr) == 0)
            return fd;
        int error = 0;
        socklen_t size = sizeof error;
        if (errno == EINPROGRESS && waitFD(fd, POLLOUT, deadline) &&
            getsockopt(fd, SOL_SOCKET, SO_ERROR, &error, &size) == 0 && error == 0)
            return fd;
    }
    close(fd);
    return -1;
}

static BOOL forwardFirstRequest(int client, int app, atomic_int *access) {
    const int64_t start = nowMillis();
    if (start < 0)
        return NO;
    const int64_t deadline = start + HANDSHAKE_MS;
    uint8_t request[CH_MAX_REQUEST_LINE];
    size_t used = 0;
    while (used < sizeof request && waitFD(client, POLLIN, deadline)) {
        ssize_t count = recv(client, request + used, sizeof request - used, 0);
        if (count < 0 && (errno == EINTR || errno == EAGAIN))
            continue;
        if (count <= 0)
            return NO;
        const uint8_t *end = memchr(request + used, '\n', (size_t)count);
        used += (size_t)count;
        if (end) {
            // No byte (including the cookie) is sent to a disallowed path.
            // Rust serves one request per connection; it never handles a pipeline.
            return ch_proxy_admit(access, request, (size_t)(end - request) + 1) &&
                   exchange(app, request, used, YES, deadline);
        }
    }
    return NO;
}

struct flow {
    uint8_t bytes[CHUNK_SIZE];
    size_t next, end;
    BOOL eof;
};

static void tunnel(int client, int app, atomic_bool *sawResponse) {
    struct pollfd sockets[] = {{.fd = client}, {.fd = app}};
    struct flow flow[2] = {0};
    for (;;) {
        for (size_t i = 0; i < 2; ++i) {
            const struct flow *input = &flow[i], *output = &flow[1 - i];
            sockets[i].events = (short)((!input->eof && input->next == input->end ? POLLIN : 0) |
                                        (output->next != output->end ? POLLOUT : 0));
            // Ignore a fully idle socket; poll reports HUP even for a zero mask.
            sockets[i].fd = sockets[i].events ? (i == 0 ? client : app) : -1;
        }
        if (!sockets[0].events && !sockets[1].events)
            return;
        int ready = poll(sockets, 2, 120000);
        if (ready < 0 && errno == EINTR)
            continue;
        if (ready <= 0)
            return;
        for (size_t i = 0; i < 2; ++i) {
            const int fd = i == 0 ? client : app, peer = i == 0 ? app : client;
            const short events = sockets[i].revents;
            struct flow *input = &flow[i], *output = &flow[1 - i];
            if (events & (POLLERR | POLLNVAL))
                return;
            if ((events & (POLLIN | POLLHUP)) && !input->eof && input->next == input->end) {
                ssize_t count = recv(fd, input->bytes, sizeof input->bytes, 0);
                if (count == 0) {
                    input->eof = YES;
                    shutdown(peer, SHUT_WR);
                } else if (count > 0) {
                    input->next = 0;
                    input->end = (size_t)count;
                    if (i == 1)
                        atomic_store(sawResponse, true);
                } else if (errno != EAGAIN && errno != EINTR) {
                    return;
                }
            }
            if ((events & POLLOUT) && output->next < output->end) {
                ssize_t count = send(fd, output->bytes + output->next, output->end - output->next, 0);
                if (count > 0)
                    output->next += (size_t)count;
                else if (count == 0 || (errno != EAGAIN && errno != EINTR))
                    return;
            } else if ((events & POLLHUP) && output->next < output->end) {
                return;
            }
        }
    }
}

@implementation CHProxy {
    dispatch_source_t _listener;
    dispatch_semaphore_t _slots;
    atomic_bool _appReplied;
    atomic_int _access;
    uint16_t _appPort;
    char _password[PASSWORD_SIZE + 1];
}

- (instancetype)initWithAppPort:(uint16_t)port {
    self = [super init];
    if (!self || port == 0)
        return nil;
    _appPort = port;
    atomic_init(&_appReplied, false);
    atomic_init(&_access, CHProxyClosed);
    _slots = dispatch_semaphore_create(MAX_TUNNELS);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == -1)
        return nil;
    struct sockaddr_in addr = loopback(0);
    socklen_t length = sizeof addr;
    if (!configureSocket(fd) || bind(fd, (const struct sockaddr *)&addr, sizeof addr) == -1 ||
        getsockname(fd, (struct sockaddr *)&addr, &length) == -1 || listen(fd, MAX_TUNNELS) == -1) {
        close(fd);
        return nil;
    }
    nw_endpoint_t endpoint = nw_endpoint_create_address((const struct sockaddr *)&addr);
    _configuration = endpoint ? nw_proxy_config_create_socksv5(endpoint) : nil;
    if (!_configuration) {
        close(fd);
        return nil;
    }
    uint8_t random[PASSWORD_SIZE / 2];
    const char hex[] = "0123456789abcdef";
    arc4random_buf(random, sizeof random);
    for (size_t i = 0; i < sizeof random; ++i) {
        _password[i * 2] = hex[random[i] >> 4];
        _password[i * 2 + 1] = hex[random[i] & 15];
    }
    nw_proxy_config_set_username_and_password(_configuration, proxy_user, _password);
    nw_proxy_config_set_failover_allowed(_configuration, false);
    if (nw_proxy_config_get_failover_allowed(_configuration)) {
        close(fd);
        return nil;
    }
    _listener = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, (uintptr_t)fd, 0,
                                       dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
    if (!_listener) {
        close(fd);
        return nil;
    }
    __weak CHProxy *weakSelf = self;
    dispatch_source_set_event_handler(_listener, ^{ [weakSelf acceptClient:fd]; });
    dispatch_source_set_cancel_handler(_listener, ^{ close(fd); });
    dispatch_activate(_listener);
    return self;
}

- (void)acceptClient:(int)fd {
    int client = accept(fd, NULL, NULL);
    if (client == -1)
        return;
    if (!configureSocket(client) || dispatch_semaphore_wait(_slots, DISPATCH_TIME_NOW) != 0) {
        close(client);
        return;
    }
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        [self serveClient:client];
        close(client);
        dispatch_semaphore_signal(self->_slots);
    });
}

- (void)serveClient:(int)client {
    const int64_t start = nowMillis();
    if (start < 0 || !authenticate(client, _password, start + HANDSHAKE_MS))
        return;
    const int64_t deadline = start + HANDSHAKE_MS;
    const BOOL allowed = allowedConnect(client, _appPort, deadline);
    const int app = allowed ? connectApp(_appPort, deadline) : -1;
    uint8_t reply[] = {5, app != -1 ? 0 : (allowed ? 5 : 2), 0, 1, 0, 0, 0, 0, 0, 0};
    BOOL ready = exchange(client, reply, sizeof reply, YES, deadline);
    if (app != -1) {
        if (ready && forwardFirstRequest(client, app, &_access))
            tunnel(client, app, &_appReplied);
        close(app);
    }
}

- (void)allowOneCollectionRequest {
    atomic_store(&_access, CHProxyCollection);
}

- (void)allowOwnerRequests {
    atomic_store(&_access, CHProxyOwner);
}

- (BOOL)sawAppResponse {
    return atomic_load(&_appReplied);
}

- (void)dealloc {
    if (_listener)
        dispatch_source_cancel(_listener);
}
@end
