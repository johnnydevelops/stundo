// Hands the watch snapshot (watch.json, written by app/src/watch.rs) to the Apple Watch
// app through WatchConnectivity: the file's bytes go into the application context under
// "watch", so the watch gets the latest one even when it was not reachable at the time.
//
// stundo_watch_activate() runs from main() before Rust takes over; stundo_watch_sync() is
// called by Rust (app/src/ios/platform.rs) after every write, on any thread.

#import <Foundation/Foundation.h>
#import <WatchConnectivity/WatchConnectivity.h>

@interface StundoWatchBridge : NSObject <WCSessionDelegate>
- (void)syncPath:(NSString *)path;
@end

@implementation StundoWatchBridge {
    dispatch_queue_t _queue;  // serializes the state below
    NSString *_lastPath;      // resent after activation / when the watch app appears
    NSData *_lastSent;
    BOOL _watchAppInstalled;  // last known; a fresh install gets the snapshot again
}

- (instancetype)init {
    if ((self = [super init])) {
        _queue = dispatch_queue_create("dev.johnnydevelops.stundo.watch", DISPATCH_QUEUE_SERIAL);
    }
    return self;
}

- (void)syncPath:(NSString *)path {
    dispatch_async(_queue, ^{
        self->_lastPath = [path copy];
        [self sendIfPossible:NO];
    });
}

// On _queue. `force` sends even if the session already holds the same context.
- (void)sendIfPossible:(BOOL)force {
    WCSession *session = WCSession.defaultSession;
    if (_lastPath == nil || session.activationState != WCSessionActivationStateActivated ||
        !session.isPaired || !session.isWatchAppInstalled) {
        return;
    }
    NSData *data = [NSData dataWithContentsOfFile:_lastPath];
    if (data == nil) {
        return;
    }
    // Unchanged since the last send (also across launches: the session keeps the context).
    if (!force && ([data isEqualToData:_lastSent] || [data isEqual:session.applicationContext[@"watch"]])) {
        _lastSent = data;
        return;
    }
    NSError *error = nil;
    if ([session updateApplicationContext:@{@"watch" : data} error:&error]) {
        _lastSent = data;
    } else {
        NSLog(@"Stundo: could not send the watch snapshot: %@", error);
    }
}

// `stateChange`: called for a watch state change (not activation), where a watch app that
// just got (re)installed needs the snapshot again although the session already holds it.
- (void)resend:(WCSession *)session stateChange:(BOOL)stateChange {
    dispatch_async(_queue, ^{
        BOOL installed = session.activationState == WCSessionActivationStateActivated &&
                         session.isPaired && session.isWatchAppInstalled;
        BOOL newlyInstalled = installed && !self->_watchAppInstalled;
        self->_watchAppInstalled = installed;
        [self sendIfPossible:stateChange && newlyInstalled];
    });
}

#pragma mark WCSessionDelegate

- (void)session:(WCSession *)session
    activationDidCompleteWithState:(WCSessionActivationState)activationState
                             error:(NSError *)error {
    if (error != nil) {
        NSLog(@"Stundo: WatchConnectivity activation failed: %@", error);
    }
    [self resend:session stateChange:NO];
}

- (void)sessionWatchStateDidChange:(WCSession *)session {
    // Paired, or the watch app got installed: send what we have.
    [self resend:session stateChange:YES];
}

- (void)sessionDidBecomeInactive:(WCSession *)session {
}

- (void)sessionDidDeactivate:(WCSession *)session {
    // The user switched to another watch: activate again for the new one.
    dispatch_async(_queue, ^{
        self->_lastSent = nil;
        self->_watchAppInstalled = NO;
    });
    [session activateSession];
}

@end

static StundoWatchBridge *bridge;  // the session's delegate is weak: keep it alive

void stundo_watch_activate(void) {
    if (bridge != nil || !WCSession.isSupported) {
        return;
    }
    bridge = [StundoWatchBridge new];
    WCSession.defaultSession.delegate = bridge;
    [WCSession.defaultSession activateSession];
}

void stundo_watch_sync(const char *path) {
    StundoWatchBridge *b = bridge;
    if (b == nil || path == NULL) {
        return;
    }
    NSString *p = [NSString stringWithUTF8String:path];
    if (p != nil) {
        [b syncPath:p];
    }
}
