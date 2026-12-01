// Videos embedded in notes (`![[clip.mp4]]`), drawn in place by AVKit.
//
// Like the work-session player, no frame crosses the FFI: AVFoundation
// decodes, and this file only lends the AppKit surface and its geometry.
// The player starts paused on its first frame; AVPlayerView's own controls
// play, scrub and set the volume, so the note keeps the native gestures.
#import <AppKit/AppKit.h>
#import <AVKit/AVKit.h>
#include <stdlib.h>
#include <math.h>

@interface ATInlineVideo : NSObject
// The note's viewport: the surface lives inside it, so a video scrolled to
// the edge is cut by the viewport instead of covering the toolbar.
@property(nonatomic, strong) NSView *clip;
@property(nonatomic, strong) NSView *surface;
@property(nonatomic, strong) AVPlayerView *view;
@property(nonatomic, strong) AVPlayer *player;
@property(nonatomic, copy) NSString *path;
@end

@implementation ATInlineVideo
- (instancetype)init {
    if (!(self = [super init])) return nil;
    _clip = [[NSView alloc] initWithFrame:NSZeroRect];
    _clip.wantsLayer = YES;
    _clip.layer.masksToBounds = YES;
    _clip.hidden = YES;
    _surface = [[NSView alloc] initWithFrame:NSZeroRect];
    _surface.wantsLayer = YES;
    _surface.layer.backgroundColor = NSColor.blackColor.CGColor;
    _surface.layer.masksToBounds = YES;
    [_clip addSubview:_surface];
    return self;
}

- (void)stop {
    [self.player pause];
    self.view.player = nil;
    [self.view removeFromSuperview];
    self.view = nil;
    [self.player replaceCurrentItemWithPlayerItem:nil];
    self.player = nil;
    self.path = nil;
}

- (void)openPath:(NSString *)path {
    if (path.length == 0 || [path isEqualToString:self.path]) return;
    [self stop];
    self.path = path;
    self.player = [AVPlayer playerWithURL:[NSURL fileURLWithPath:path]];
    // A note's video is a document: it ends where it ends and stays there,
    // unlike the work-session player where the recent position matters.
    self.player.actionAtItemEnd = AVPlayerActionAtItemEndPause;
    self.view = [[AVPlayerView alloc] initWithFrame:self.surface.bounds];
    self.view.controlsStyle = AVPlayerViewControlsStyleFloating;
    self.view.videoGravity = AVLayerVideoGravityResizeAspect;
    self.view.allowsPictureInPicturePlayback = NO;
    self.view.player = self.player;
    self.view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    self.view.autoresizesSubviews = YES;
    [self.surface addSubview:self.view];
}

// `frame` is the video, `viewport` the note's visible rectangle. Hiding
// pauses so a video scrolled entirely away costs no decoder or speaker.
- (void)placeIn:(NSView *)host frame:(NSRect)frame viewport:(NSRect)viewport radius:(CGFloat)radius visible:(BOOL)visible {
    self.surface.layer.cornerRadius = radius;
    self.view.layer.cornerRadius = radius;
    self.view.layer.masksToBounds = YES;
    if (!visible || !host) {
        if (!self.clip.isHidden) [self.player pause];
        self.clip.hidden = YES;
        return;
    }
    if (self.clip.superview != host) {
        [self.clip removeFromSuperview];
        self.clip.autoresizingMask = NSViewNotSizable;
        [host addSubview:self.clip positioned:NSWindowAbove relativeTo:nil];
    }
    self.clip.hidden = NO;
    if (!NSEqualRects(viewport, self.clip.frame)) self.clip.frame = viewport;
    // The clip is a plain (bottom-left) view inside eframe's view, which is
    // flipped; the distance from the topflipped host becomes a distance from
    // the bottom inside the clip.
    CGFloat dx = frame.origin.x - viewport.origin.x;
    CGFloat dy = frame.origin.y - viewport.origin.y;
    if (host.isFlipped != self.clip.isFlipped) dy = viewport.size.height - dy - frame.size.height;
    NSRect local = NSMakeRect(dx, dy, frame.size.width, frame.size.height);
    if (!NSEqualRects(local, self.surface.frame)) self.surface.frame = local;
}

- (double)duration {
    double d = CMTimeGetSeconds(self.player.currentItem.duration);
    return isfinite(d) && d > 0 ? d : 0;
}

- (NSInteger)status {
    AVPlayerItem *item = self.player.currentItem;
    if (!item || item.status == AVPlayerItemStatusUnknown) return 0;
    return item.status == AVPlayerItemStatusReadyToPlay ? 1 : -1;
}
@end

// The surfaces must be created and placed from AppKit's main thread; a
// headless test thread asks first and falls back to the card.
bool ateliet_inline_is_main(void) {
    return NSThread.isMainThread;
}

void *ateliet_inline_create(void) {
    NSCAssert(NSThread.isMainThread, @"inline video must run on the main thread");
    return (__bridge_retained void *)[[ATInlineVideo alloc] init];
}

void ateliet_inline_open(void *handle, const char *path) {
    ATInlineVideo *video = (__bridge ATInlineVideo *)handle;
    if (!video || !path) return;
    [video openPath:[NSString stringWithUTF8String:path]];
}

static NSRect ateliet_rect_in_view(NSView *host, double sw, double sh,
                                   double x, double y, double w, double h) {
    NSRect bounds = host.bounds;
    double sx = bounds.size.width / sw, sy = bounds.size.height / sh;
    double top = host.isFlipped ? NSMinY(bounds) + y * sy : NSMaxY(bounds) - (y + h) * sy;
    return NSMakeRect(NSMinX(bounds) + x * sx, top, MAX(1, w * sx), MAX(1, h * sy));
}

void ateliet_inline_place(void *handle, void *view, double sw, double sh,
                          double vx, double vy, double vw, double vh,
                          double cx, double cy, double cw, double ch, double radius, int visible) {
    ATInlineVideo *video = (__bridge ATInlineVideo *)handle;
    NSView *host = (__bridge NSView *)view;
    if (!video) return;
    if (!host || sw <= 0 || sh <= 0) { [video placeIn:nil frame:NSZeroRect viewport:NSZeroRect radius:0 visible:NO]; return; }
    NSRect frame = ateliet_rect_in_view(host, sw, sh, vx, vy, vw, vh);
    NSRect viewport = ateliet_rect_in_view(host, sw, sh, cx, cy, cw, ch);
    BOOL shown = visible && host.window.isVisible && !host.window.isMiniaturized;
    [video placeIn:host frame:frame viewport:viewport radius:radius visible:shown];
}

// 0 while the item is unknown, 1 when ready, -1 when AVFoundation refused it.
int ateliet_inline_status(void *handle) {
    ATInlineVideo *video = (__bridge ATInlineVideo *)handle;
    return video ? (int)[video status] : -1;
}

// The presentation size once known (0 handles while loading).
void ateliet_inline_size(void *handle, double *w, double *h, double *seconds) {
    ATInlineVideo *video = (__bridge ATInlineVideo *)handle;
    CGSize size = CGSizeZero;
    if (video && video.player.currentItem.status == AVPlayerItemStatusReadyToPlay) {
        size = video.player.currentItem.presentationSize;
    }
    if (w) *w = size.width;
    if (h) *h = size.height;
    if (seconds) *seconds = video ? [video duration] : 0;
}

void ateliet_inline_pause(void *handle) {
    ATInlineVideo *video = (__bridge ATInlineVideo *)handle;
    [video.player pause];
}

void ateliet_inline_destroy(void *handle) {
    ATInlineVideo *video = (__bridge_transfer ATInlineVideo *)handle;
    [video stop];
    video = nil;
}
