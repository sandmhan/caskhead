#import <Foundation/Foundation.h>
#import <Network/Network.h>

// Private, authenticated SOCKS5 gate. It can open only the already-reserved
// numeric app endpoint, never DNS, a system proxy, or a client-supplied socket.
@interface CHProxy : NSObject
- (instancetype)initWithAppPort:(uint16_t)port;
@property(nonatomic, strong, readonly) nw_proxy_config_t configuration;
@property(nonatomic, readonly) BOOL sawAppResponse;
- (void)allowOneCollectionRequest;
- (void)allowOwnerRequests;
@end
