// Video wallpapers for Ateliet. AVAssetReader decodes video on a utility
// queue, scales frames down with vImage and publishes the newest BGRA buffer
// under a mutex. The egui side copies it when it is ready to draw; no frame is
// ever pushed into the UI thread.
#import <AVFoundation/AVFoundation.h>
#import <Accelerate/Accelerate.h>
#import <CoreVideo/CoreVideo.h>
#import <QuartzCore/QuartzCore.h>
#import <Foundation/Foundation.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <unistd.h>

@interface ATWallpaperVideo : NSObject {
    pthread_mutex_t _lock;
    atomic_bool _stopped;
    uint8_t *_frame;
    int _width;
    int _height;
    unsigned long _serial;
}
@property (nonatomic, copy) NSString *path;
@property (nonatomic, assign) int maxWidth;
@property (nonatomic, strong) dispatch_queue_t queue;
@property (nonatomic, strong) AVAssetReader *reader;
@property (nonatomic, strong) AVAssetReaderTrackOutput *output;
@property (nonatomic, copy) NSString *error;
- (int)readInto:(uint8_t *)dst capacity:(int)capacity width:(int *)w height:(int *)h stride:(int *)stride serial:(unsigned long *)serial;
@end

@implementation ATWallpaperVideo

- (instancetype)initWithPath:(NSString *)path maxWidth:(int)maxWidth {
    self = [super init];
    if (!self) return nil;
    _path = [path copy];
    _maxWidth = maxWidth > 0 ? maxWidth : 960;
    pthread_mutex_init(&_lock, NULL);
    atomic_init(&_stopped, false);
    _queue = dispatch_queue_create("md.ateliet.wallpaper-video", DISPATCH_QUEUE_SERIAL);
    dispatch_async(_queue, ^{
        [self run];
    });
    return self;
}

- (void)setErrorText:(NSString *)text {
    @synchronized (self) {
        if (!self.error) self.error = text;
    }
}

- (BOOL)openReader {
    NSURL *url = [NSURL fileURLWithPath:self.path];
    AVURLAsset *asset = [AVURLAsset URLAssetWithURL:url options:nil];
    NSArray<AVAssetTrack *> *tracks = [asset tracksWithMediaType:AVMediaTypeVideo];
    if (tracks.count == 0) {
        [self setErrorText:@"O arquivo não tem uma faixa de vídeo."];
        return NO;
    }
    NSError *error = nil;
    AVAssetReader *reader = [AVAssetReader assetReaderWithAsset:asset error:&error];
    if (!reader) {
        [self setErrorText:error.localizedDescription ?: @"Não foi possível ler o vídeo."];
        return NO;
    }
    AVAssetTrack *track = tracks.firstObject;
    CGSize natural = track.naturalSize;
    int targetW = natural.width > 0 ? MIN(self.maxWidth, (int)natural.width) : self.maxWidth;
    int targetH = natural.width > 0 ? (int)llround(natural.height * targetW / natural.width) : 0;
    NSMutableDictionary *settings = [@{ (id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA) } mutableCopy];
    // Ask VideoToolbox for a small frame; if it ignores these keys, publish:
    // still scales with vImage below.
    if (targetW > 0 && targetH > 0) {
        settings[(id)kCVPixelBufferWidthKey] = @(targetW);
        settings[(id)kCVPixelBufferHeightKey] = @(targetH);
    }
    AVAssetReaderTrackOutput *output = [AVAssetReaderTrackOutput assetReaderTrackOutputWithTrack:track outputSettings:settings];
    output.alwaysCopiesSampleData = NO;
    if (![reader canAddOutput:output]) {
        [self setErrorText:@"Não foi possível preparar a decodificação do vídeo."];
        return NO;
    }
    [reader addOutput:output];
    if (![reader startReading]) {
        [self setErrorText:reader.error.localizedDescription ?: @"Não foi possível iniciar o vídeo."];
        return NO;
    }
    self.reader = reader;
    self.output = output;
    return YES;
}

/// Scale one decoded frame into the shared buffer. Runs on the decode queue.
- (void)publish:(CVImageBufferRef)pixel {
    CVPixelBufferLockBaseAddress(pixel, kCVPixelBufferLock_ReadOnly);
    void *base = CVPixelBufferGetBaseAddress(pixel);
    size_t sw = CVPixelBufferGetWidth(pixel);
    size_t sh = CVPixelBufferGetHeight(pixel);
    size_t srcStride = CVPixelBufferGetBytesPerRow(pixel);
    if (!base || sw == 0 || sh == 0) {
        CVPixelBufferUnlockBaseAddress(pixel, kCVPixelBufferLock_ReadOnly);
        return;
    }
    int targetW = sw > (size_t)self.maxWidth ? self.maxWidth : (int)sw;
    int targetH = (int)llround((double)sh * (double)targetW / (double)sw);
    if (targetH < 1) targetH = 1;
    size_t dstStride = (size_t)targetW * 4;
    uint8_t *dst = malloc(dstStride * (size_t)targetH);
    if (!dst) {
        CVPixelBufferUnlockBaseAddress(pixel, kCVPixelBufferLock_ReadOnly);
        return;
    }
    if (targetW == (int)sw) {
        for (size_t row = 0; row < sh; row++) {
            memcpy(dst + row * dstStride, (uint8_t *)base + row * srcStride, dstStride);
        }
    } else {
        vImage_Buffer src = { base, sh, sw, srcStride };
        vImage_Buffer out = { dst, (vImagePixelCount)targetH, (vImagePixelCount)targetW, dstStride };
        vImageScale_ARGB8888(&src, &out, NULL, kvImageNoFlags);
    }
    CVPixelBufferUnlockBaseAddress(pixel, kCVPixelBufferLock_ReadOnly);

    pthread_mutex_lock(&_lock);
    free(_frame);
    _frame = dst;
    _width = targetW;
    _height = targetH;
    _serial++;
    pthread_mutex_unlock(&_lock);
}

- (void)run {
    double loopBase = CACurrentMediaTime();
    double firstPts = -1.0;
    double lastPublish = 0;
    while (!atomic_load(&_stopped)) {
        @autoreleasepool {
            if (!self.reader || self.reader.status != AVAssetReaderStatusReading) {
                [self.reader cancelReading];
                self.reader = nil;
                self.output = nil;
                if (![self openReader]) return;
                loopBase = CACurrentMediaTime();
                firstPts = -1.0;
            }
            CMSampleBufferRef sample = [self.output copyNextSampleBuffer];
            if (!sample) {
                if (self.reader.status == AVAssetReaderStatusFailed) {
                    [self setErrorText:self.reader.error.localizedDescription ?: @"O vídeo parou de ser lido."];
                    return;
                }
                // end of file: start again from the first frame
                [self.reader cancelReading];
                self.reader = nil;
                self.output = nil;
                continue;
            }
            CMTime pts = CMSampleBufferGetPresentationTimeStamp(sample);
            double seconds = CMTimeGetSeconds(pts);
            if (!isfinite(seconds)) seconds = 0;
            if (firstPts < 0) firstPts = seconds;
            double target = loopBase + (seconds - firstPts);
            double now = CACurrentMediaTime();
            if (target > now) {
                usleep((useconds_t)((target - now) * 1000000.0));
            }
            if (atomic_load(&_stopped)) {
                CFRelease(sample);
                break;
            }
            // The wallpaper redraws at a calm rate; do not scale 60 frames a
            // second just to keep the newest one.
            double clock = CACurrentMediaTime();
            if (clock - lastPublish >= 1.0 / 12.0) {
                lastPublish = clock;
                CVImageBufferRef pixel = CMSampleBufferGetImageBuffer(sample);
                if (pixel) [self publish:pixel];
            }
            CFRelease(sample);
        }
    }
}

- (void)stop {
    atomic_store(&_stopped, true);
    @synchronized (self) {
        [self.reader cancelReading];
    }
    dispatch_sync(self.queue, ^{});
}

- (void)dealloc {
    free(_frame);
    pthread_mutex_destroy(&_lock);
}

- (int)readInto:(uint8_t *)dst capacity:(int)capacity width:(int *)w height:(int *)h stride:(int *)stride serial:(unsigned long *)serial {
    int result = 0;
    pthread_mutex_lock(&_lock);
    if (_frame && _width > 0 && _height > 0) {
        int need = _width * _height * 4;
        *w = _width;
        *h = _height;
        *stride = _width * 4;
        if (*serial == _serial) {
            result = 0;
        } else if (need > capacity) {
            result = -1;
        } else {
            memcpy(dst, _frame, (size_t)need);
            *serial = _serial;
            result = 1;
        }
    }
    pthread_mutex_unlock(&_lock);
    return result;
}

@end

void *ateliet_wallpaper_video_create(const char *path, int max_width) {
    @autoreleasepool {
        if (!path) return NULL;
        NSString *text = [NSString stringWithUTF8String:path];
        if (!text || ![[NSFileManager defaultManager] fileExistsAtPath:text]) return NULL;
        ATWallpaperVideo *video = [[ATWallpaperVideo alloc] initWithPath:text maxWidth:max_width];
        return (__bridge_retained void *)video;
    }
}

int ateliet_wallpaper_video_read(void *handle, unsigned char *dst, int capacity, int *w, int *h, int *stride, unsigned long *serial) {
    ATWallpaperVideo *video = (__bridge ATWallpaperVideo *)handle;
    if (!video || !dst || capacity <= 0 || !w || !h || !stride || !serial) return 0;
    return [video readInto:dst capacity:capacity width:w height:h stride:stride serial:serial];
}

char *ateliet_wallpaper_video_error(void *handle) {
    ATWallpaperVideo *video = (__bridge ATWallpaperVideo *)handle;
    if (!video) return NULL;
    @synchronized (video) {
        return video.error ? strdup(video.error.UTF8String) : NULL;
    }
}

void ateliet_wallpaper_video_free(char *value) {
    free(value);
}

void ateliet_wallpaper_video_destroy(void *handle) {
    if (!handle) return;
    ATWallpaperVideo *video = (__bridge_transfer ATWallpaperVideo *)handle;
    [video stop];
}
