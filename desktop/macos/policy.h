#ifndef CASKHEAD_MACOS_POLICY_H
#define CASKHEAD_MACOS_POLICY_H

#include <stdatomic.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum { CH_RECORD_BYTES = 65, CH_MAX_REQUEST_LINE = 1024 };

bool ch_valid_record(const char *record, size_t length);
bool ch_prepare_lease(int fd);
bool ch_read_lease(int fd, char record[CH_RECORD_BYTES], int timeout_ms);
/* A live pipe has no additional data, EOF, or error pending. Never renew. */
bool ch_lease_live(int fd);
struct sockaddr_in;
/* Address check only; does not establish listener state. */
uint16_t ch_loopback_port(const struct sockaddr_in *addr);
/* Returns zero unless fd is the reserved IPv4 loopback TCP listener. */
uint16_t ch_listener_port(int fd);
bool ch_app_url(const char *origin, const char *url);
/* Each explicit bootstrap load permits one exact main-frame collection GET. */
typedef enum { CHBootstrapCancel, CHBootstrapAllow, CHBootstrapFail } CHBootstrapAction;
CHBootstrapAction ch_bootstrap_action(bool already_allowed, bool main_frame, bool exact_collection,
                                      bool get, bool download);
/* Authenticated collection response only; other bootstrap gates remain separate. */
bool ch_bootstrap_response(long status, const char *content_type);
bool ch_flight_return(const char *origin, const char *current, const char *previous);
bool ch_proxy_destination(uint16_t app_port, const uint8_t *address, size_t length,
                          uint8_t type, uint16_t port);
/* First HTTP line only. Rust never serves a second request on this connection. */
bool ch_proxy_request_line(const uint8_t *line, size_t length);
/* Concurrent tunnels share one collection request per explicit startup load. */
enum { CHProxyClosed, CHProxyCollection, CHProxyOwner };
bool ch_proxy_admit(atomic_int *access, const uint8_t *line, size_t length);

/* Native page zoom is window-local; percentages avoid cumulative rounding. */
enum { CH_PAGE_ZOOM_DEFAULT_PERCENT = 100 };
typedef enum { CHPageZoomIn, CHPageZoomOut, CHPageZoomReset } CHPageZoomAction;
int ch_page_zoom_percent(int current_percent, CHPageZoomAction action);

#endif
