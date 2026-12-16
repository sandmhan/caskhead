/* Caskhead's single private AppKit window; never invoke as a standalone viewer. */
#include <stdbool.h>

typedef enum { CHBootstrapCancel, CHBootstrapAllow, CHBootstrapFail } CHBootstrapAction;

static CHBootstrapAction ch_bootstrap_action(bool alreadyAllowed, bool mainFrame, bool exactCollection,
                                             bool get, bool download) {
    if (!mainFrame)
        return CHBootstrapCancel;
    return !alreadyAllowed && exactCollection && get && !download ? CHBootstrapAllow : CHBootstrapFail;
}

// Compile with -x c -DCH_TEST_BOOTSTRAP_ACTION -UNDEBUG to exercise the policy without an SDK.
#ifdef CH_TEST_BOOTSTRAP_ACTION
#include <assert.h>

int main(void) {
    // Already allowed, main frame, exact collection URL, GET, download.
    assert(ch_bootstrap_action(false, true, true, true, false) == CHBootstrapAllow);
    // A repeated main-frame action must fail, even if it asks for the original URL.
    assert(ch_bootstrap_action(true, true, true, true, false) == CHBootstrapFail);
    assert(ch_bootstrap_action(true, true, false, true, false) == CHBootstrapFail);
    assert(ch_bootstrap_action(false, true, false, true, false) == CHBootstrapFail);
    assert(ch_bootstrap_action(false, true, true, false, false) == CHBootstrapFail);
    assert(ch_bootstrap_action(false, true, true, true, true) == CHBootstrapFail);
    assert(ch_bootstrap_action(false, false, true, true, false) == CHBootstrapCancel);
    return 0;
}
#else
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <dispatch/dispatch.h>

#import "policy.h"
#import "proxy.h"

#include <stdlib.h>
#include <string.h>
#include <unistd.h>

@interface CHWebView : WKWebView
@end

@implementation CHWebView
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)sender { return NSDragOperationNone; }
- (NSDragOperation)draggingUpdated:(id<NSDraggingInfo>)sender { return NSDragOperationNone; }
- (BOOL)performDragOperation:(id<NSDraggingInfo>)sender { return NO; }
@end

typedef NS_ENUM(NSUInteger, CHState) {
    CHStarting, CHProbing, CHProvisioning, CHLoading, CHReady, CHClosing
};

@interface CHViewer : NSObject <NSApplicationDelegate, NSWindowDelegate, NSMenuItemValidation,
                                WKNavigationDelegate, WKUIDelegate>
- (instancetype)initWithPort:(uint16_t)port credential:(NSString *)credential;
@end

@implementation CHViewer {
    uint16_t _port;
    NSString *_origin;
    NSURL *_collection;
    NSString *_credential;
    CHState _state;
    BOOL _bootstrapActionAccepted;
    dispatch_source_t _lease;
    NSURL *_rulesDirectory;
    CHProxy *_proxy;
    WKWebsiteDataStore *_store;
    NSHTTPCookie *_cookie;
    NSWindow *_window;
    NSButton *_back;
    CHWebView *_view;
    WKNavigation *_bootstrap;
    int _zoomPercent;
}

- (instancetype)initWithPort:(uint16_t)port credential:(NSString *)credential {
    if ((self = [super init])) {
        _port = port;
        _zoomPercent = CH_PAGE_ZOOM_DEFAULT_PERCENT;
        _origin = port == 80 ? @"http://127.0.0.1" : [NSString stringWithFormat:@"http://127.0.0.1:%u", (unsigned)port];
        _collection = [NSURL URLWithString:[_origin stringByAppendingString:@"/owner/collection"]];
        _credential = credential;
    }
    return self;
}

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    if (!ch_lease_live(STDIN_FILENO)) {
        [self finish:EXIT_SUCCESS];
        return;
    }
    // The lease can become readable because of EOF, an error or a second
    // record. All of them disconnect even while a native sheet is open.
    _lease = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, STDIN_FILENO, 0, dispatch_get_main_queue());
    if (!_lease) {
        [self finish:EXIT_FAILURE];
        return;
    }
    __weak CHViewer *weakSelf = self;
    dispatch_source_set_event_handler(_lease, ^{ [weakSelf finish:EXIT_SUCCESS]; });
    dispatch_activate(_lease);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 15 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        CHViewer *viewer = weakSelf;
        if (viewer && viewer->_state != CHReady && viewer->_state != CHClosing)
            [viewer finish:EXIT_FAILURE];
    });
    if (![self prepareRules])
        [self finish:EXIT_FAILURE];
}

- (BOOL)prepareRules {
    // WebKit compiles rule lists to files. Use a mode-0700 throwaway directory;
    // this policy contains only a public loopback address, never a secret.
    NSString *path = [NSTemporaryDirectory() stringByAppendingPathComponent:@"caskhead-rules.XXXXXX"];
    if (!path.fileSystemRepresentation)
        return NO;
    char *temporary = strdup(path.fileSystemRepresentation);
    if (!temporary)
        return NO;
    if (mkdtemp(temporary))
        _rulesDirectory = [NSURL fileURLWithFileSystemRepresentation:temporary isDirectory:YES relativeToURL:nil];
    free(temporary);
    if (!_rulesDirectory)
        return NO;
    WKContentRuleListStore *rules = [WKContentRuleListStore storeWithURL:_rulesDirectory];
    if (!rules)
        return NO;
    // Subresource policy (including cookies) in addition to navigation and
    // fixed-destination transport. URL schemes, ports and paths are not inferred
    // from cookie scoping. Both regexes and the Cocoa delegate are deny-first.
    NSString *escaped = [_origin stringByReplacingOccurrencesOfString:@"." withString:@"[.]"];
    NSString *allow = [NSString stringWithFormat:@"^%@/owner(/[a-zA-Z0-9._-]+)*/?(#.*)?$", escaped];
    NSArray *policy = @[
        @{@"trigger": @{@"url-filter": @".*"}, @"action": @{@"type": @"block"}},
        @{@"trigger": @{@"url-filter": @".*"}, @"action": @{@"type": @"block-cookies"}},
        @{@"trigger": @{@"url-filter": allow, @"url-filter-is-case-sensitive": @YES},
          @"action": @{@"type": @"ignore-previous-rules"}}
    ];
    NSData *json = [NSJSONSerialization dataWithJSONObject:policy options:0 error:NULL];
    NSString *encoded = json ? [[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding] : nil;
    if (!encoded)
        return NO;
    [rules compileContentRuleListForIdentifier:@"private-owner-only" encodedContentRuleList:encoded
                           completionHandler:^(WKContentRuleList *list, NSError *error) {
        if (self->_state != CHStarting)
            return;
        if (!list || error || !ch_lease_live(STDIN_FILENO)) {
            [self finish:EXIT_FAILURE];
            return;
        }
        [self probeWithRules:list];
    }];
    return YES;
}

- (void)probeWithRules:(WKContentRuleList *)rules {
    _proxy = [[CHProxy alloc] initWithAppPort:_port];
    _store = [WKWebsiteDataStore nonPersistentDataStore];
    if (!_proxy.configuration || !_store || _store.isPersistent) {
        [self finish:EXIT_FAILURE];
        return;
    }
    _store.proxyConfigurations = @[_proxy.configuration];
    // The store can return a copy. Check policy, not object identity; the
    // authenticated cookieless probe below verifies the actual transport.
    NSArray<nw_proxy_config_t> *configured = _store.proxyConfigurations;
    if (configured.count != 1 || nw_proxy_config_get_failover_allowed(configured.firstObject)) {
        [self finish:EXIT_FAILURE];
        return;
    }
    WKWebViewConfiguration *config = [[WKWebViewConfiguration alloc] init];
    config.websiteDataStore = _store;
    config.allowsAirPlayForMediaPlayback = NO;
    config.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeAll;
    config.preferences.javaScriptCanOpenWindowsAutomatically = NO;
    config.preferences.elementFullscreenEnabled = NO;
    [config.userContentController addContentRuleList:rules];
    // Suppress context-menu handoffs and optional APIs the app does not use.
    // Not a sandbox boundary; only the owner app's own JS is allowed to load.
    NSString *guard = @"(()=>{addEventListener('contextmenu', e => e.preventDefault(), true);"
                      @"addEventListener('dragstart', e => e.preventDefault(), true);"
                      @"const disabled = {value:undefined,writable:false,configurable:false};"
                      @"for (const name of ['geolocation','clipboard','mediaDevices','serviceWorker'])"
                      @" Object.defineProperty(Navigator.prototype, name, disabled);"
                      @"for (const name of ['RTCPeerConnection','webkitRTCPeerConnection','WebTransport','Notification'])"
                      @" Object.defineProperty(window, name, disabled);"
                      @"Object.defineProperty(window, 'print', {value:()=>{},writable:false,configurable:false});})();";
    [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:guard
                  injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:NO]];
    _view = [[CHWebView alloc] initWithFrame:NSMakeRect(0, 0, 1080, 760) configuration:config];
    if (!_view || _view.configuration.websiteDataStore != _store || _view.configuration.websiteDataStore.isPersistent) {
        [self finish:EXIT_FAILURE];
        return;
    }
    _view.navigationDelegate = self;
    _view.UIDelegate = self;
    _view.inspectable = NO;
    _view.allowsLinkPreview = NO;
    _view.allowsBackForwardNavigationGestures = NO;
    [_view unregisterDraggedTypes];
    // Prove WebKit uses our gate for a real, credential-free GET before
    // writing any cookie. Empty proxy configurations use system settings.
    _state = CHProbing;
    [self loadCollection];
}

- (void)loadCollection {
    // A new allowance is issued only for each of the two explicit loads.
    _bootstrapActionAccepted = NO;
    NSURLRequest *request = [NSURLRequest requestWithURL:_collection cachePolicy:NSURLRequestReloadIgnoringLocalCacheData
                                         timeoutInterval:10];
    _bootstrap = [_view loadRequest:request];
    if (!_bootstrap)
        [self finish:EXIT_FAILURE];
}

- (BOOL)validCookie:(NSHTTPCookie *)cookie {
    return cookie.HTTPOnly && cookie.sessionOnly && !cookie.secure && cookie.expiresDate == nil &&
           [cookie.domain isEqualToString:@"127.0.0.1"] && [cookie.path isEqualToString:@"/owner"] &&
           [cookie.name isEqualToString:@"caskhead_owner"] && [cookie.value isEqualToString:_credential] &&
           [cookie.sameSitePolicy isEqualToString:NSHTTPCookieSameSiteStrict];
}

- (void)provision {
    if (_state != CHProvisioning || !ch_lease_live(STDIN_FILENO)) {
        [self finish:EXIT_FAILURE];
        return;
    }
    // Use the public cookie parser for HttpOnly and a host-only cookie. This
    // header is local data: no server exchange, page script or request sees it.
    NSString *value = [NSString stringWithFormat:@"caskhead_owner=%@; Path=/owner; HttpOnly; SameSite=Strict", _credential];
    NSArray<NSHTTPCookie *> *parsed = [NSHTTPCookie cookiesWithResponseHeaderFields:@{@"Set-Cookie": value}
                                                                           forURL:_collection];
    if (parsed.count != 1 || ![self validCookie:parsed.firstObject]) {
        [self finish:EXIT_FAILURE];
        return;
    }
    _cookie = parsed.firstObject;
    [_store.httpCookieStore setCookie:_cookie completionHandler:^{
        if (self->_state != CHProvisioning)
            return;
        [self->_store.httpCookieStore getAllCookies:^(NSArray<NSHTTPCookie *> *cookies) {
            if (self->_state != CHProvisioning)
                return;
            if (cookies.count != 1 || ![self validCookie:cookies.firstObject] || !ch_lease_live(STDIN_FILENO)) {
                [self finish:EXIT_FAILURE];
                return;
            }
            self->_credential = nil;
            self->_state = CHLoading;
            [self loadCollection];
        }];
    }];
}

- (void)showWindow {
    if (_window || _state != CHReady)
        return;
    _window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 1080, 760)
                                        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                                  NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                                          backing:NSBackingStoreBuffered defer:NO];
    _window.title = @"Caskhead";
    _window.restorable = NO;
    _window.releasedWhenClosed = NO;
    _window.delegate = self;
    _back = [NSButton buttonWithTitle:@"Back to private flight" target:self action:@selector(returnToFlight:)];
    _back.hidden = YES;
    NSStackView *layout = [NSStackView stackViewWithViews:@[_back, _view]];
    layout.orientation = NSUserInterfaceLayoutOrientationVertical;
    layout.distribution = NSStackViewDistributionFill;
    layout.alignment = NSLayoutAttributeLeading;
    layout.spacing = 0;
    layout.detachesHiddenViews = YES;
    _window.contentView = layout;
    [_view.widthAnchor constraintEqualToAnchor:layout.widthAnchor].active = YES;
    [self setupMenu];
    [_window center];
    [_window makeKeyAndOrderFront:nil];
    [_window makeFirstResponder:_view];
    [NSApp activate];
}

- (void)setupMenu {
    NSMenu *bar = [[NSMenu alloc] initWithTitle:@""];
    NSMenuItem *app = [[NSMenuItem alloc] initWithTitle:@"Caskhead" action:NULL keyEquivalent:@""];
    app.submenu = [[NSMenu alloc] initWithTitle:@"Caskhead"];
    [app.submenu addItemWithTitle:@"Close window" action:@selector(performClose:) keyEquivalent:@"w"];
    [app.submenu addItemWithTitle:@"Quit Caskhead" action:@selector(terminate:) keyEquivalent:@"q"];
    [bar addItem:app];

    NSMenuItem *view = [[NSMenuItem alloc] initWithTitle:@"View" action:NULL keyEquivalent:@""];
    view.submenu = [[NSMenu alloc] initWithTitle:@"View"];
    [self addZoomItem:@"Zoom In" key:@"+" action:CHPageZoomIn toMenu:view.submenu];
    // Match unshifted Command-= too, without a duplicate item in the View menu.
    NSMenuItem *equal = [self addZoomItem:@"Zoom In" key:@"=" action:CHPageZoomIn toMenu:view.submenu];
    equal.hidden = YES;
    equal.allowsKeyEquivalentWhenHidden = YES;
    [self addZoomItem:@"Zoom Out" key:@"-" action:CHPageZoomOut toMenu:view.submenu];
    [self addZoomItem:@"Reset Zoom (100%)" key:@"0" action:CHPageZoomReset toMenu:view.submenu];
    [bar addItem:view];
    NSApp.mainMenu = bar;
}

- (NSMenuItem *)addZoomItem:(NSString *)title key:(NSString *)key action:(CHPageZoomAction)action
                    toMenu:(NSMenu *)menu {
    NSMenuItem *item = [menu addItemWithTitle:title action:@selector(changePageZoom:) keyEquivalent:key];
    item.target = self;
    item.tag = action;
    item.keyEquivalentModifierMask = NSEventModifierFlagCommand;
    return item;
}

- (BOOL)canZoomPage {
    return _state == CHReady && _view && _window.isKeyWindow && !_window.attachedSheet;
}

- (BOOL)validateMenuItem:(NSMenuItem *)item {
    if (item.action == @selector(changePageZoom:))
        return [self canZoomPage] && ch_page_zoom_percent(_zoomPercent, (CHPageZoomAction)item.tag) != _zoomPercent;
    return YES;
}

- (void)changePageZoom:(NSMenuItem *)item {
    if (![self canZoomPage])
        return;
    const int percent = ch_page_zoom_percent(_zoomPercent, (CHPageZoomAction)item.tag);
    if (percent != _zoomPercent) {
        _zoomPercent = percent;
        // Reflow the existing document; do not navigate or touch the edit's focus.
        _view.pageZoom = percent / 100.0;
    }
}

- (BOOL)appURL:(NSURL *)url {
    return url && ch_app_url(_origin.UTF8String, url.absoluteString.UTF8String);
}

- (void)webView:(WKWebView *)webView decidePolicyForNavigationAction:(WKNavigationAction *)action
    decisionHandler:(void (^)(WKNavigationActionPolicy))decision {
    const BOOL mainFrame = action.targetFrame.isMainFrame;
    const BOOL get = [action.request.HTTPMethod isEqualToString:@"GET"];
    if (_state == CHProbing || _state == CHLoading) {
        const BOOL exactCollection = [action.request.URL.absoluteString isEqualToString:_collection.absoluteString];
        const CHBootstrapAction policy = ch_bootstrap_action(_bootstrapActionAccepted, mainFrame,
                                                             exactCollection, get, action.shouldPerformDownload);
        if (policy == CHBootstrapAllow)
            _bootstrapActionAccepted = YES;
        decision(policy == CHBootstrapAllow ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
        if (policy == CHBootstrapFail)
            [self finish:EXIT_FAILURE];
        return;
    }
    const BOOL ready = _state == CHReady;
    if (ready && mainFrame && [self appURL:action.request.URL] && !action.shouldPerformDownload &&
        (get || [action.request.HTTPMethod isEqualToString:@"POST"])) {
        decision(WKNavigationActionPolicyAllow);
        return;
    }
    decision(WKNavigationActionPolicyCancel);
    if (ready && (action.shouldPerformDownload || [action.request.URL.scheme isEqualToString:@"blob"]))
        [self unavailable:@"Saving private exports is not available in this macOS viewer. No file was saved."];
}

- (void)webView:(WKWebView *)webView decidePolicyForNavigationResponse:(WKNavigationResponse *)response
    decisionHandler:(void (^)(WKNavigationResponsePolicy))decision {
    NSHTTPURLResponse *http = [response.response isKindOfClass:[NSHTTPURLResponse class]] ? (id)response.response : nil;
    const BOOL appMain = response.isForMainFrame && [self appURL:http.URL];
    if (_state == CHProbing) {
        const BOOL proxied = appMain && [http.URL isEqual:_collection] && http.statusCode == 401 && _proxy.sawAppResponse;
        if (proxied) {
            _state = CHProvisioning;
            // Forget the probe before canceling it; its failure can arrive during the next load.
            _bootstrap = nil;
        }
        decision(WKNavigationResponsePolicyCancel);  // never render the probe
        if (proxied)
            dispatch_async(dispatch_get_main_queue(), ^{ [self provision]; });
        else
            [self finish:EXIT_FAILURE];
        return;
    }
    const BOOL live = _state == CHLoading || _state == CHReady;
    const BOOL attach = [http valueForHTTPHeaderField:@"Content-Disposition"].length != 0;
    const BOOL render = live && appMain && !attach && response.canShowMIMEType &&
                        [http.MIMEType isEqualToString:@"text/html"];
    if (_state == CHLoading && response.isForMainFrame) {
        const BOOL valid = render && http.statusCode == 200 && [http.URL isEqual:_collection];
        decision(valid ? WKNavigationResponsePolicyAllow : WKNavigationResponsePolicyCancel);
        // Policy cancellation need not deliver a failure for the tracked navigation.
        if (!valid)
            [self finish:EXIT_FAILURE];
        return;
    }
    decision(render ? WKNavigationResponsePolicyAllow : WKNavigationResponsePolicyCancel);
    if (live && appMain && attach)
        [self unavailable:@"Saving private exports is not available in this macOS viewer. No file was saved."];
}

- (void)webView:(WKWebView *)webView didReceiveServerRedirectForProvisionalNavigation:(WKNavigation *)navigation {
    // Main-frame notification: WebKit can skip a second action decision for an
    // identical request. Never let a same-URL redirect become a successful launch.
    if (_state == CHProbing || _state == CHProvisioning || _state == CHLoading)
        [self finish:EXIT_FAILURE];
}

- (void)webView:(WKWebView *)webView didStartProvisionalNavigation:(WKNavigation *)navigation {
    _back.hidden = YES;
}

- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    if (_state == CHLoading && navigation && navigation == _bootstrap && [webView.URL isEqual:_collection]) {
        _state = CHReady;
        [self showWindow];
    }
    if (_state == CHReady)
        _back.hidden = ![self canReturnToFlight];
}

- (void)failBootstrapNavigation:(WKNavigation *)navigation {
    if (navigation && navigation == _bootstrap && (_state == CHProbing || _state == CHLoading))
        [self finish:EXIT_FAILURE];
}

- (void)webView:(WKWebView *)webView didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self failBootstrapNavigation:navigation];
}

- (void)webView:(WKWebView *)webView didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self failBootstrapNavigation:navigation];
}

- (BOOL)canReturnToFlight {
    return ch_flight_return(_origin.UTF8String, _view.URL.absoluteString.UTF8String,
                            _view.backForwardList.backItem.URL.absoluteString.UTF8String);
}

- (void)returnToFlight:(id)sender {
    if (_state == CHReady && !_view.isLoading && [self canReturnToFlight])
        [_view goToBackForwardListItem:_view.backForwardList.backItem];
}

- (WKWebView *)webView:(WKWebView *)webView createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
    forNavigationAction:(WKNavigationAction *)navigationAction windowFeatures:(WKWindowFeatures *)windowFeatures {
    return nil;
}

- (void)webView:(WKWebView *)webView runOpenPanelWithParameters:(WKOpenPanelParameters *)parameters
    initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(NSArray<NSURL *> *))completion {
    completion(nil);
    [self unavailable:@"Local file selection is not available in this macOS viewer. No file was opened."];
}

- (void)webView:(WKWebView *)webView requestMediaCapturePermissionForOrigin:(WKSecurityOrigin *)origin
    initiatedByFrame:(WKFrameInfo *)frame type:(WKMediaCaptureType)type decisionHandler:(void (^)(WKPermissionDecision))decision {
    decision(WKPermissionDecisionDeny);
}

- (void)webView:(WKWebView *)webView didReceiveAuthenticationChallenge:(NSURLAuthenticationChallenge *)challenge
    completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential *))completion {
    completion(NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView *)webView {
    [self finish:EXIT_FAILURE];
}

- (void)unavailable:(NSString *)message {
    if (_state != CHReady || !_window || _window.attachedSheet)
        return;
    NSAlert *alert = [[NSAlert alloc] init];
    alert.messageText = message;
    [alert addButtonWithTitle:@"OK"];
    [alert beginSheetModalForWindow:_window completionHandler:nil];
}

- (BOOL)windowShouldClose:(NSWindow *)sender {
    [self confirmClose];
    return NO;
}

- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)sender {
    [self confirmClose];
    return NSTerminateCancel;
}

- (void)confirmClose {
    if (_state == CHClosing)
        return;
    if (!_window) {
        [self finish:EXIT_SUCCESS];
        return;
    }
    if (_window.attachedSheet)
        return;
    NSAlert *alert = [[NSAlert alloc] init];
    alert.messageText = @"Close Caskhead?";
    alert.informativeText = @"Unsaved changes in this window will be lost. If a save was interrupted, "
                            @"check the collection after reopening before trying again.";
    [alert addButtonWithTitle:@"Keep open"];
    NSButton *close = [alert addButtonWithTitle:@"Close Caskhead"];
    close.keyEquivalent = @"";
    [alert beginSheetModalForWindow:_window completionHandler:^(NSModalResponse response) {
        if (response == NSAlertSecondButtonReturn)
            [self finish:EXIT_SUCCESS];
    }];
}

- (void)finish:(int)status {
    if (_state == CHClosing)
        return;
    _state = CHClosing;
    if (_lease)
        dispatch_source_cancel(_lease);
    _credential = nil;
    [_window orderOut:nil];
    [_view stopLoading];
    _view.navigationDelegate = nil;
    _view.UIDelegate = nil;
    [_view removeFromSuperview];
    _view = nil;
    if (!_cookie) {
        [self exitWithStatus:status];
        return;
    }
    // No reload/retry on close or disconnect. Keep the listener and proxy
    // reserved while detaching the view and asking WebKit to erase its cookie.
    [_store.httpCookieStore deleteCookie:_cookie completionHandler:^{ [self exitWithStatus:status]; }];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        [self exitWithStatus:status];
    });
}

- (void)exitWithStatus:(int)status {
    if (_rulesDirectory)
        [[NSFileManager defaultManager] removeItemAtURL:_rulesDirectory error:NULL];
    _Exit(status);
}
@end

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        char record[CH_RECORD_BYTES];
        const uint16_t port = ch_listener_port(STDOUT_FILENO);
        if (argc != 1 || !port || !ch_prepare_lease(STDIN_FILENO) || !ch_read_lease(STDIN_FILENO, record, 3000))
            return EXIT_FAILURE;
        NSString *credential = [[NSString alloc] initWithBytes:record length:64 encoding:NSASCIIStringEncoding];
        // Never turn FD 1 into a stream or pass either inherited FD to WebKit.
        // They remain reserved until the native process has torn its view down.
        volatile char *clear = record;
        for (size_t i = 0; i < sizeof record; ++i)
            clear[i] = '\0';
        if (!credential || !ch_lease_live(STDIN_FILENO))
            return EXIT_FAILURE;
        NSApplication *app = [NSApplication sharedApplication];
        if (![app setActivationPolicy:NSApplicationActivationPolicyRegular])
            return EXIT_FAILURE;
        __attribute__((objc_precise_lifetime)) CHViewer *viewer =
            [[CHViewer alloc] initWithPort:port credential:credential];
        credential = nil;
        app.delegate = viewer;
        [app run];
        return EXIT_FAILURE;
    }
}
#endif
