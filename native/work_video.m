// The only native boundary: a main-thread-owned, retained controller.
// No video frames cross the Rust FFI. AVKit/WebKit own decoding and clocks.
#import <AppKit/AppKit.h>
#import <AVKit/AVKit.h>
#import <WebKit/WebKit.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <stdbool.h>

@class ATWorkVideo;

@protocol ATLocalControls <NSObject>
- (void)localControlsVisible:(BOOL)visible;
@end

// A borderless PiP window still needs to become key so AVKit's controls and
// keyboard shortcuts work.
@interface ATPipPanel : NSPanel
@end
@implementation ATPipPanel
- (BOOL)canBecomeKeyWindow { return YES; }
- (BOOL)canBecomeMainWindow { return NO; }
// A borderless window has no close button, so AppKit's performClose: does
// not consult the delegate; ask it and then take the window away.
- (void)performClose:(id)sender {
    id<NSWindowDelegate> delegate = self.delegate;
    if ([delegate respondsToSelector:@selector(windowShouldClose:)] && ![delegate windowShouldClose:self]) return;
    [self orderOut:nil];
}
@end

// The rounded view of the detached player: it reveals a compact chrome when
// the pointer is inside and hides it when the pointer leaves, like PiP.
@interface ATPipContentView : NSView
@property(nonatomic, weak) NSView *chrome;
@property(nonatomic, strong) NSTrackingArea *tracking;
- (void)revealChrome;
- (void)concealChrome;
@end
@implementation ATPipContentView
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (self.tracking) [self removeTrackingArea:self.tracking];
    self.tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect options:NSTrackingMouseEnteredAndExited | NSTrackingMouseMoved | NSTrackingActiveAlways | NSTrackingInVisibleRect owner:self userInfo:nil];
    [self addTrackingArea:self.tracking];
}
- (void)mouseEntered:(NSEvent *)event {
    [self revealChrome];
}
- (void)mouseMoved:(NSEvent *)event {
    [self revealChrome];
}
- (void)mouseExited:(NSEvent *)event {
    [self concealChrome];
}
- (void)revealChrome {
    if (!self.chrome) return;
    self.chrome.hidden = NO;
    self.chrome.alphaValue = 1.0;
}
- (void)concealChrome {
    if (!self.chrome) return;
    [NSAnimationContext runAnimationGroup:^(NSAnimationContext *c) {
        c.duration = 0.2;
        self.chrome.animator.alphaValue = 0.0;
    } completionHandler:^{
        if (self.chrome.alphaValue < 0.01) self.chrome.hidden = YES;
    }];
}
@end

// A local AVPlayerView that hides its floating controls as soon as the
// pointer leaves the picture. AVKit's own auto-hide delay is too long for a
// panel that shares the window with the note, and the controls end up over
// the text after the pointer has moved away.
@class ATWorkVideo;
@interface ATLocalPlayerView : AVPlayerView
@property(nonatomic, weak) id<ATLocalControls> owner;
@property(nonatomic, strong) NSTrackingArea *hoverTracking;
@property(nonatomic) NSUInteger hoverGeneration;
@end

@implementation ATLocalPlayerView
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (self.hoverTracking) [self removeTrackingArea:self.hoverTracking];
    self.hoverTracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseEnteredAndExited | NSTrackingMouseMoved | NSTrackingActiveInKeyWindow | NSTrackingInVisibleRect
        owner:self userInfo:nil];
    [self addTrackingArea:self.hoverTracking];
}
- (void)mouseEntered:(NSEvent *)event { self.hoverGeneration++; [self.owner localControlsVisible:YES]; }
- (void)mouseMoved:(NSEvent *)event { self.hoverGeneration++; [self.owner localControlsVisible:YES]; }
- (void)mouseExited:(NSEvent *)event {
    // Give the pointer a moment to reach AVKit's volume popover, but hide
    // much faster than AVKit's own floating-controls delay.
    NSUInteger generation = ++self.hoverGeneration;
    __weak ATLocalPlayerView *weakSelf = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(0.35 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        ATLocalPlayerView *strongSelf = weakSelf;
        if (strongSelf && strongSelf.hoverGeneration == generation) [strongSelf.owner localControlsVisible:NO];
    });
}
@end

@interface ATVideoMessages : NSObject <WKScriptMessageHandler>
@property(nonatomic, weak) ATWorkVideo *owner;
@end

@interface ATWorkVideo : NSObject <NSWindowDelegate, WKNavigationDelegate, WKUIDelegate, NSGestureRecognizerDelegate, ATLocalControls>
@property(nonatomic, strong) ATPipPanel *panel;
@property(nonatomic, strong) NSView *chrome;
@property(nonatomic, strong) NSTextField *chromeTitle;
@property(nonatomic) NSPoint dragStart;
@property(nonatomic) NSPoint dragOrigin;
@property(nonatomic) BOOL didFitAspect;
@property(nonatomic, strong) NSView *surface;
@property(nonatomic, strong) AVPlayerView *localView;
@property(nonatomic, strong) AVPlayer *player;
@property(nonatomic, strong) WKWebView *web;
@property(nonatomic, strong) NSButton *pin;
@property(nonatomic, weak) NSView *host;
@property(nonatomic) NSInteger mode; // 0 hidden, 1 in the app, 2 explicitly detached
@property(nonatomic) BOOL pinned;
@property(nonatomic) BOOL ready;
@property(nonatomic) BOOL wantsPlayback;
@property(nonatomic) BOOL suspended;
@property(nonatomic) BOOL buffering;
@property(nonatomic) BOOL stateChanged;
@property(nonatomic) NSUInteger commandSerial;
@property(nonatomic, copy) NSString *presentationRequested;
@property(nonatomic, copy) NSString *page;
@property(nonatomic, copy) NSString *title;
@property(nonatomic, copy) NSString *error;
@property(nonatomic, copy) NSString *external;
@property(nonatomic, copy) NSString *origin;
@property(nonatomic, copy) NSString *videoID;
@property(nonatomic) double position;
@property(nonatomic) BOOL playing;

@property(nonatomic) NSUInteger generation;
- (void)receive:(NSDictionary *)data;
- (void)stop;
- (void)pause;
@end

@implementation ATVideoMessages
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message {
    // Subframes (including the remote YouTube frame) cannot write app state.
    if (message.webView == self.owner.web && message.frameInfo.isMainFrame && [message.body isKindOfClass:NSDictionary.class]) {
        [self.owner receive:message.body];
    }
}
@end

@implementation ATWorkVideo
- (void)localControlsVisible:(BOOL)visible {
    if (!self.localView) return;
    self.localView.controlsStyle = visible ? AVPlayerViewControlsStyleFloating : AVPlayerViewControlsStyleNone;
}

- (instancetype)init {
    if (!(self = [super init])) return nil;
    _title = @"Vídeo"; _error = @""; _external = @""; _videoID = @"";
    _presentationRequested = @""; _pinned = YES;
    // No window is created until the user explicitly detaches the video.
    _surface = [[NSView alloc] initWithFrame:NSZeroRect];
    _surface.wantsLayer = YES;
    _surface.layer.backgroundColor = NSColor.blackColor.CGColor;
    _surface.layer.masksToBounds = YES;
    _surface.hidden = YES; _suspended = YES;
    return self;
}
- (BOOL)presented {
    NSWindow *window = self.surface.window;
    return !self.surface.isHiddenOrHasHiddenAncestor && window.isVisible && !window.isMiniaturized;
}
- (void)playWhenVisible {
    if (!self.wantsPlayback || !self.ready || !self.presented) return;
    [self.player play];

}
- (NSButton *)pipButton:(NSString *)symbol tip:(NSString *)tip action:(SEL)action {
    NSImage *image = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:tip];
    NSButton *button = [NSButton buttonWithImage:image target:self action:action];
    button.bordered = NO;
    button.imagePosition = NSImageOnly;
    button.contentTintColor = [NSColor colorWithWhite:1 alpha:0.92];
    button.toolTip = tip;
    button.translatesAutoresizingMaskIntoConstraints = NO;
    [NSLayoutConstraint activateConstraints:@[
        [button.widthAnchor constraintEqualToConstant:24],
        [button.heightAnchor constraintEqualToConstant:24]
    ]];
    return button;
}

// The detached player is a PiP-style window: no title bar, rounded corners,
// floating over the work, video under a slim chrome that appears on hover.
- (void)makePanel {
    if (self.panel) return;
    self.panel = [[ATPipPanel alloc] initWithContentRect:NSMakeRect(0, 0, 460, 259)
        styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable
        backing:NSBackingStoreBuffered defer:NO];
    self.panel.title = self.title;
    self.panel.opaque = NO;
    self.panel.backgroundColor = NSColor.clearColor;
    self.panel.hasShadow = YES;
    self.panel.movableByWindowBackground = YES;
    self.panel.acceptsMouseMovedEvents = YES;
    self.panel.releasedWhenClosed = NO;
    self.panel.hidesOnDeactivate = NO;
    self.panel.becomesKeyOnlyIfNeeded = YES;
    self.panel.delegate = self;
    self.panel.collectionBehavior = NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorCanJoinAllSpaces;
    self.panel.contentMinSize = NSMakeSize(280, 158);
    self.panel.level = NSFloatingWindowLevel;
    self.pinned = YES;
    // A new name: the old detached window had a toolbar, so its saved frame
    // (short and wide) is not the shape of a PiP.
    [self.panel setFrameAutosaveName:@"AtelietVideoPip"];

    ATPipContentView *content = [[ATPipContentView alloc] initWithFrame:NSMakeRect(0, 0, 460, 259)];
    content.wantsLayer = YES;
    content.layer.backgroundColor = NSColor.blackColor.CGColor;
    content.layer.cornerRadius = 12;
    content.layer.masksToBounds = YES;
    content.layer.borderWidth = 0.5;
    content.layer.borderColor = [NSColor colorWithWhite:1 alpha:0.18].CGColor;
    self.panel.contentView = content;
    // The window's frame view paints the shadow/background; round it too so
    // the PiP is a rounded rectangle rather than a square black card.
    NSView *frameView = content.superview;
    frameView.wantsLayer = YES;
    frameView.layer.cornerRadius = 12;
    frameView.layer.masksToBounds = YES;

    // A plain dark scrim: `behindWindow` materials draw under the video
    // sibling, and white controls need contrast over a bright frame.
    NSView *chrome = [[NSView alloc] initWithFrame:NSMakeRect(0, 227, 460, 32)];
    chrome.autoresizingMask = NSViewWidthSizable | NSViewMinYMargin;
    chrome.wantsLayer = YES;
    chrome.layer.backgroundColor = [NSColor colorWithWhite:0 alpha:0.5].CGColor;
    chrome.layer.masksToBounds = YES;
    chrome.alphaValue = 0;
    chrome.hidden = YES;
    self.chrome = chrome;
    content.chrome = chrome;

    self.chromeTitle = [NSTextField labelWithString:self.title];
    self.chromeTitle.font = [NSFont systemFontOfSize:11.5 weight:NSFontWeightSemibold];
    self.chromeTitle.textColor = [NSColor colorWithWhite:1 alpha:0.94];
    self.chromeTitle.lineBreakMode = NSLineBreakByTruncatingTail;
    self.chromeTitle.translatesAutoresizingMaskIntoConstraints = NO;

    NSStackView *actions = [[NSStackView alloc] initWithFrame:NSZeroRect];
    actions.translatesAutoresizingMaskIntoConstraints = NO;
    actions.orientation = NSUserInterfaceLayoutOrientationHorizontal;
    actions.spacing = 2;
    [actions addArrangedSubview:[self pipButton:@"pip.exit" tip:@"Voltar ao Ateliet" action:@selector(returnToApp:)]];
    [actions addArrangedSubview:[self pipButton:@"arrow.up.forward.app" tip:@"Abrir no app padrão" action:@selector(openExternal:)]];
    [actions addArrangedSubview:[self pipButton:@"xmark" tip:@"Fechar" action:@selector(closePanel:)]];
    [chrome addSubview:self.chromeTitle];
    [chrome addSubview:actions];
    [NSLayoutConstraint activateConstraints:@[
        [self.chromeTitle.leadingAnchor constraintEqualToAnchor:chrome.leadingAnchor constant:12],
        [self.chromeTitle.centerYAnchor constraintEqualToAnchor:chrome.centerYAnchor],
        [self.chromeTitle.trailingAnchor constraintLessThanOrEqualToAnchor:actions.leadingAnchor constant:-8],
        [actions.trailingAnchor constraintEqualToAnchor:chrome.trailingAnchor constant:-8],
        [actions.centerYAnchor constraintEqualToAnchor:chrome.centerYAnchor]
    ]];
    [content addSubview:chrome];

    NSPanGestureRecognizer *pan = [[NSPanGestureRecognizer alloc] initWithTarget:self action:@selector(panWindow:)];
    pan.delegate = self;
    [content addGestureRecognizer:pan];

    NSRect screen = (self.host.window.screen ?: NSScreen.mainScreen).visibleFrame;
    NSRect frame = self.panel.frame;
    frame.size = NSMakeSize(480, 270);
    frame.origin = NSMakePoint(NSMaxX(screen) - frame.size.width - 24, NSMinY(screen) + 40);
    if (![self.panel setFrameUsingName:@"AtelietVideoPip"]) [self.panel setFrame:frame display:NO];
    [content revealChrome];
}

- (void)closePanel:(id)sender {
    [self.panel performClose:nil];
}

- (void)panWindow:(NSPanGestureRecognizer *)gesture {
    if (!self.panel) return;
    NSPoint pointer = [NSEvent mouseLocation];
    if (gesture.state == NSGestureRecognizerStateBegan) {
        self.dragStart = pointer;
        self.dragOrigin = self.panel.frame.origin;
    } else if (gesture.state == NSGestureRecognizerStateChanged) {
        [self.panel setFrameOrigin:NSMakePoint(self.dragOrigin.x + pointer.x - self.dragStart.x,
                                               self.dragOrigin.y + pointer.y - self.dragStart.y)];
    }
}

- (BOOL)gestureRecognizer:(NSGestureRecognizer *)gesture shouldRecognizeSimultaneouslyWithGestureRecognizer:(NSGestureRecognizer *)other {
    // AVKit keeps its own click, scrub and fullscreen gestures.
    return YES;
}
// A PiP keeps the video's shape: on the first ready item the window adopts
// the presentation aspect (so a 2.4:1 film has no letterbox bars).
- (void)fitAspect {
    if (!self.panel || self.didFitAspect) return;
    AVPlayerItem *item = self.player.currentItem;
    if (!item || item.status != AVPlayerItemStatusReadyToPlay) return;
    CGSize size = item.presentationSize;
    if (size.width <= 0 || size.height <= 0) return;
    self.didFitAspect = YES;
    self.panel.contentAspectRatio = size;
    NSRect screen = (self.panel.screen ?: NSScreen.mainScreen).visibleFrame;
    NSRect frame = self.panel.frame;
    CGFloat width = frame.size.width;
    CGFloat height = width * size.height / size.width;
    if (height < 158) { height = 158; width = height * size.width / size.height; }
    if (height > screen.size.height * 0.7) { height = screen.size.height * 0.7; width = height * size.width / size.height; }
    if (width > screen.size.width * 0.6) { width = screen.size.width * 0.6; height = width * size.height / size.width; }
    CGFloat top = NSMaxY(frame);
    frame.size = NSMakeSize(width, height);
    frame.origin.y = top - height;
    [self.panel setFrame:frame display:YES animate:YES];
}

- (void)setNotice:(NSString *)message {
    if (![self.error isEqualToString:message ?: @""]) self.stateChanged = YES;
    self.error = message ?: @"";
    if (self.panel.styleMask & NSWindowStyleMaskTitled) self.panel.subtitle = self.error;
}
- (void)togglePin:(id)sender {
    if (self.pin) self.pinned = self.pin.state == NSControlStateValueOn;
    self.panel.level = self.pinned ? NSFloatingWindowLevel : NSNormalWindowLevel;
}
- (void)returnToApp:(id)sender {
    self.presentationRequested = @"docked";
    // Rust reserves the space on the next layout pass before moving the view.
    [self.host.window makeKeyAndOrderFront:nil];
}
- (void)syncWebState {
    if (!self.web) return;
    NSString *js = [NSString stringWithFormat:@"window.atelietSetState && window.atelietSetState(%lu, %@, %@)",
        (unsigned long)self.commandSerial, self.wantsPlayback ? @"true" : @"false", self.presented ? @"true" : @"false"];
    [self.web evaluateJavaScript:js completionHandler:nil];
}
- (void)setSurfaceHidden:(BOOL)hidden {
    if (hidden == self.surface.isHidden) return;
    // Capture the user's intent before suspending. A waiting player has rate
    // zero too, but still intends to play; it must not become a manual pause.
    if (hidden) [self capturePosition];
    self.suspended = hidden;
    self.surface.hidden = hidden;
    self.commandSerial++; self.stateChanged = YES;
    if (hidden) { [self.player pause]; self.playing = NO; }
    else [self playWhenVisible];
    [self syncWebState];
}
- (void)placeIn:(NSView *)host frame:(NSRect)frame mode:(NSInteger)mode {
    self.host = host;
    // Do not reopen a panel closed by the user while Rust awaits the event.
    if (self.presentationRequested.length) return;
    if (mode == 2) {
        [self makePanel];
        if (self.surface.superview != self.panel.contentView) {
            [self setSurfaceHidden:YES];
            [self.surface removeFromSuperview];
            self.surface.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
            self.surface.frame = self.panel.contentView.bounds;
            [self.panel.contentView addSubview:self.surface positioned:NSWindowBelow relativeTo:nil];
        }
        if (self.mode != 2) { [self.panel deminiaturize:nil]; [self.panel orderFront:nil]; }
        [self setSurfaceHidden:self.panel.isMiniaturized];
    } else {
        if (self.surface.superview != host) [self setSurfaceHidden:YES];
        if (self.panel.isVisible) [self.panel orderOut:nil];
        if (mode != 1) {
            [self setSurfaceHidden:YES]; self.mode = mode;
            return; // Never resize a suspended WebKit/AVKit view to zero.
        }
        if (host && self.surface.superview != host) {
            [self.surface removeFromSuperview];
            self.surface.autoresizingMask = NSViewNotSizable;
            [host addSubview:self.surface positioned:NSWindowAbove relativeTo:nil];
        }
        if (!NSEqualRects(frame, self.surface.frame)) self.surface.frame = frame;
        BOOL fits = frame.size.width >= 199.5 && frame.size.height >= 199.5 && NSContainsRect(host.bounds, frame);
        [self setSurfaceHidden:mode != 1 || !host || !fits || !host.window.isVisible || host.window.isMiniaturized];
    }
    self.mode = mode;
}
- (void)openExternal:(id)sender {
    NSURL *url = [NSURL URLWithString:self.external];
    if (url.isFileURL || [@[@"https", @"http"] containsObject:url.scheme]) {
        [self pause];
        [NSWorkspace.sharedWorkspace openURL:url];
    }
}
- (void)capturePosition {
    if (self.player) {
        double t = CMTimeGetSeconds(self.player.currentTime);
        if (isfinite(t)) self.position = MAX(0, t);
        double duration = CMTimeGetSeconds(self.player.currentItem.duration);
        if (isfinite(duration) && duration > 0 && self.position >= duration - 0.25) self.position = 0;
        self.playing = self.player.timeControlStatus == AVPlayerTimeControlStatusPlaying;
        self.buffering = self.player.timeControlStatus == AVPlayerTimeControlStatusWaitingToPlayAtSpecifiedRate;
        if (self.ready && !self.suspended && self.presented) {
            if (self.playing) self.wantsPlayback = YES;
            else if (!self.buffering) self.wantsPlayback = NO;
        }
        if (self.player.currentItem.status == AVPlayerItemStatusFailed) {
            [self setNotice:@"Não foi possível ler este vídeo. Tente outro formato ou abra no app padrão."];
        }
        [self fitAspect];
    }
}
- (void)pause {
    [self capturePosition];
    self.wantsPlayback = NO; self.playing = NO;
    self.commandSerial++; self.stateChanged = YES;
    [self.player pause]; [self syncWebState];
}
- (void)requestPlay {
    self.wantsPlayback = YES;
    self.commandSerial++; self.stateChanged = YES;
    [self playWhenVisible]; [self syncWebState];
}
- (void)stop {
    [self pause];
    self.generation++; self.ready = NO; self.buffering = NO;
    [self.web.configuration.userContentController removeScriptMessageHandlerForName:@"video"];
    self.web.navigationDelegate = nil; self.web.UIDelegate = nil;
    [self.web stopLoading]; [self.web removeFromSuperview]; self.web = nil;
    self.localView.player = nil; [self.localView removeFromSuperview]; self.localView = nil;
    [self.player replaceCurrentItemWithPlayerItem:nil]; self.player = nil;
}
- (BOOL)windowShouldClose:(NSWindow *)sender {
    [self pause]; [self setSurfaceHidden:YES];
    self.presentationRequested = @"collapsed";
    return YES;
}
- (void)windowWillMiniaturize:(NSNotification *)note { [self pause]; }
- (void)windowDidDeminiaturize:(NSNotification *)note { [self setSurfaceHidden:NO]; }
- (void)receive:(NSDictionary *)data {
    if ([data[@"ready"] boolValue]) {
        self.ready = YES; self.stateChanged = YES;
        // Commands issued before the wrapper or the iframe existed converge
        // here. The wrapper starts invisible and never autoplays on its own.
        [self syncWebState];
    }
    if ([data[@"error"] isKindOfClass:NSString.class]) [self setNotice:data[@"error"]];
    if ([data[@"serial"] unsignedIntegerValue] != self.commandSerial) return;
    if ([data[@"id"] isKindOfClass:NSString.class]) {
        NSString *id = data[@"id"];
        NSCharacterSet *allowed = [NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-"];
        if (id.length == 11 && [id rangeOfCharacterFromSet:allowed.invertedSet].location == NSNotFound) {
            self.videoID = id;
            self.external = [@"https://www.youtube.com/watch?v=" stringByAppendingString:id];
        }
    }
    if ([data[@"position"] isKindOfClass:NSNumber.class]) {
        double t = [data[@"position"] doubleValue];
        if (isfinite(t)) self.position = MAX(0, t);
    }
    if ([data[@"playing"] isKindOfClass:NSNumber.class]) {
        BOOL playing = [data[@"playing"] boolValue];
        if (self.playing != playing) self.stateChanged = YES;
        self.playing = playing;
        self.buffering = [data[@"buffering"] boolValue];
        if ([data[@"intent"] isKindOfClass:NSNumber.class]) self.wantsPlayback = [data[@"intent"] boolValue];
        if (self.playing) [self setNotice:@""];
        if (!self.presented && self.playing) [self syncWebState];
    }
    if ([data[@"title"] isKindOfClass:NSString.class]) {
        NSString *title = data[@"title"];
        NSRange range = [title rangeOfComposedCharacterSequencesForRange:NSMakeRange(0, MIN(200, title.length))];
        self.title = [title substringWithRange:range];
        self.panel.title = self.title;
        if (self.chromeTitle) self.chromeTitle.stringValue = self.title;
    }
    if ([data[@"error"] isKindOfClass:NSString.class]) [self setNotice:data[@"error"]];
}
- (void)mount:(NSView *)view {
    view.frame = self.surface.bounds;
    view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    [self.surface addSubview:view];
}
- (void)load:(NSDictionary *)source {
    [self stop];
    self.position = MAX(0, [source[@"position"] doubleValue]);
    [self setNotice:@""];
    self.title = source[@"title"] ?: @"Vídeo";
    self.panel.title = self.title;
    if (self.chromeTitle) self.chromeTitle.stringValue = self.title;
    self.pinned = [source[@"pinned"] boolValue];
    if (self.pin) { self.pin.state = self.pinned ? NSControlStateValueOn : NSControlStateValueOff; [self togglePin:nil]; }
    self.wantsPlayback = YES; self.commandSerial++;
    self.stateChanged = YES;
    self.didFitAspect = NO;
    NSDictionary *media = source[@"source"];
    if ([media[@"kind"] isEqual:@"local"]) {
        self.videoID = @"";
        NSURL *url = [NSURL fileURLWithPath:media[@"path"]];
        self.external = url.absoluteString;
        self.player = [AVPlayer playerWithURL:url];
        ATLocalPlayerView *local = [[ATLocalPlayerView alloc] initWithFrame:self.surface.bounds];
        local.owner = self;
        self.localView = local;
        self.localView.controlsStyle = AVPlayerViewControlsStyleFloating;
        self.localView.videoGravity = AVLayerVideoGravityResizeAspect;
        self.localView.allowsPictureInPicturePlayback = YES;
        self.localView.player = self.player;
        [self mount:self.localView];
        NSUInteger generation = self.generation;
        __weak ATWorkVideo *weak = self;
        [self.player seekToTime:CMTimeMakeWithSeconds(self.position, 600) completionHandler:^(BOOL finished) {
            dispatch_async(dispatch_get_main_queue(), ^{
                ATWorkVideo *owner = weak;
                if (finished && owner.generation == generation) { owner.ready = YES; [owner playWhenVisible]; }
            });
        }];
    } else {
        NSString *id = media[@"id"];
        self.videoID = id;
        self.external = [@"https://www.youtube.com/watch?v=" stringByAppendingString:id];
        WKWebViewConfiguration *configuration = [[WKWebViewConfiguration alloc] init];
        configuration.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone;
        ATVideoMessages *messages = [[ATVideoMessages alloc] init]; messages.owner = self;
        [configuration.userContentController addScriptMessageHandler:messages name:@"video"];
        self.web = [[WKWebView alloc] initWithFrame:self.surface.bounds configuration:configuration];
        self.web.navigationDelegate = self; self.web.UIDelegate = self;
        [self mount:self.web];
        NSString *bundle = NSBundle.mainBundle.bundleIdentifier ?: @"md.ateliet.app";
        NSString *origin = [[@"https://" stringByAppendingString:bundle] lowercaseString];
        self.origin = origin;
        NSDictionary *config = @{@"id":id, @"position":@(self.position), @"origin":origin};
        NSString *json = [[NSString alloc] initWithData:[NSJSONSerialization dataWithJSONObject:config options:0 error:nil] encoding:NSUTF8StringEncoding];
        NSString *html = [self.page stringByReplacingOccurrencesOfString:@"__ATELIET_CONFIG__" withString:json];
        [self.web loadHTMLString:html baseURL:[NSURL URLWithString:origin]];
    }
}
- (void)webView:(WKWebView *)webView decidePolicyForNavigationAction:(WKNavigationAction *)action decisionHandler:(void (^)(WKNavigationActionPolicy))handler {
    // The trusted wrapper stays in place. Remote links open outside the app.
    NSURL *url = action.request.URL;
    BOOL trusted = [url.absoluteString isEqual:@"about:blank"] ||
        ([url.scheme isEqual:@"https"] && [url.host isEqual:[NSURL URLWithString:self.origin].host]);
    if ((action.targetFrame.isMainFrame && !trusted) || !action.targetFrame) {
        if (action.navigationType == WKNavigationTypeLinkActivated && [@[@"https", @"http"] containsObject:url.scheme]) {
            [self pause]; [NSWorkspace.sharedWorkspace openURL:url];
        }
        handler(WKNavigationActionPolicyCancel); return;
    }
    handler(WKNavigationActionPolicyAllow);
}
- (WKWebView *)webView:(WKWebView *)webView createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration forNavigationAction:(WKNavigationAction *)action windowFeatures:(WKWindowFeatures *)features {
    NSURL *url = action.request.URL;
    if ([@[@"https", @"http"] containsObject:url.scheme]) { [self pause]; [NSWorkspace.sharedWorkspace openURL:url]; }
    return nil;
}
- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    [self syncWebState];
}
- (void)webView:(WKWebView *)webView didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    if (error.code != NSURLErrorCancelled) [self setNotice:@"Sem conexão com o YouTube. Verifique a rede ou abra no navegador."];
}
- (void)webViewWebContentProcessDidTerminate:(WKWebView *)webView {
    self.playing = NO; self.ready = NO;
    [self setNotice:@"A conexão do player foi interrompida. Tente novamente para retomar daqui."];
}
@end

// Every entry point must run on the application's main thread.
void *ateliet_video_create(const char *html) {
    NSCAssert(NSThread.isMainThread, @"video must run on the main thread");
    ATWorkVideo *video = [[ATWorkVideo alloc] init];
    video.page = [NSString stringWithUTF8String:html];
    return (__bridge_retained void *)video;
}
void ateliet_video_open(void *handle, const char *json) {
    ATWorkVideo *video = (__bridge ATWorkVideo *)handle;
    NSData *data = [[NSString stringWithUTF8String:json] dataUsingEncoding:NSUTF8StringEncoding];
    NSDictionary *source = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if ([source isKindOfClass:NSDictionary.class]) [video load:source];
}
void ateliet_video_toggle(void *handle) {
    ATWorkVideo *video = (__bridge ATWorkVideo *)handle;
    [video capturePosition];
    if (video.wantsPlayback || video.playing) [video pause];
    else [video requestPlay];
}
void ateliet_video_pause(void *handle) { [(__bridge ATWorkVideo *)handle pause]; }
void ateliet_video_play(void *handle) { [(__bridge ATWorkVideo *)handle requestPlay]; }
// Coordinates arrive in egui points, relative to its root viewport. Scaling
// against the actual host bounds handles Retina and egui zoom independently.
void ateliet_video_place(void *handle, void *view, double sw, double sh,
                         double x, double y, double w, double h, int mode) {
    ATWorkVideo *video = (__bridge ATWorkVideo *)handle;
    NSView *host = (__bridge NSView *)view;
    if (!host || sw <= 0 || sh <= 0) { [video setSurfaceHidden:YES]; return; }
    NSRect bounds = host.bounds;
    double sx = bounds.size.width / sw, sy = bounds.size.height / sh;
    double top = host.isFlipped ? NSMinY(bounds) + y * sy : NSMaxY(bounds) - (y + h) * sy;
    NSRect frame = NSMakeRect(NSMinX(bounds) + x * sx, top, w * sx, h * sy);
    [video placeIn:host frame:frame mode:mode];
}
bool ateliet_video_has_event(void *handle) {
    ATWorkVideo *video = (__bridge ATWorkVideo *)handle;
    return video.presentationRequested.length != 0 || video.stateChanged;
}
char *ateliet_video_snapshot(void *handle) {
    ATWorkVideo *video = (__bridge ATWorkVideo *)handle;
    [video capturePosition];
    NSDictionary *snapshot = @{@"position":@(video.position), @"playing":@(video.playing),
        @"visible":@(video.presented), @"pinned":@(video.pinned),
        @"ready":@(video.ready), @"buffering":@(video.buffering), @"suspended":@(video.suspended),
        @"intent":@(video.wantsPlayback),
        @"title":video.title, @"error":video.error, @"id":video.videoID, @"presentation":video.presentationRequested};
    video.presentationRequested = @""; video.stateChanged = NO;
    NSData *data = [NSJSONSerialization dataWithJSONObject:snapshot options:0 error:nil];
    if (!data) return NULL;
    NSString *json = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    return strdup(json.UTF8String);
}
void ateliet_video_free_string(char *value) { free(value); }
void ateliet_video_destroy(void *handle) {
    ATWorkVideo *video = (__bridge_transfer ATWorkVideo *)handle;
    [video stop]; [video.surface removeFromSuperview];
    video.panel.delegate = nil; [video.panel close];
}
