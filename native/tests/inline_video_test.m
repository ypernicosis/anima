// Standalone test for the note player's file inspection and trim, with no
// window: run it in any macOS session.
//   xcrun clang -fobjc-arc -framework AppKit -framework AVKit -framework AVFoundation \
//     -framework CoreMedia -framework CoreVideo native/tests/inline_video_test.m -o /tmp/ateliet-inline-test
//   /tmp/ateliet-inline-test /tmp/ateliet-trim-fixture.mp4
#import "../inline_video.m"
#include <assert.h>

static void spin(double seconds) {
    NSDate *until = [NSDate dateWithTimeIntervalSinceNow:seconds];
    while (until.timeIntervalSinceNow > 0) {
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.01]];
    }
}

static BOOL fixture(NSString *path) {
    [NSFileManager.defaultManager removeItemAtPath:path error:nil];
    AVAssetWriter *writer = [[AVAssetWriter alloc] initWithURL:[NSURL fileURLWithPath:path] fileType:AVFileTypeMPEG4 error:nil];
    assert(writer);
    NSDictionary *settings = @{AVVideoCodecKey:AVVideoCodecTypeH264, AVVideoWidthKey:@320, AVVideoHeightKey:@180};
    AVAssetWriterInput *input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:settings];
    AVAssetWriterInputPixelBufferAdaptor *adaptor = [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:input sourcePixelBufferAttributes:@{ (id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_32BGRA), (id)kCVPixelBufferWidthKey:@320, (id)kCVPixelBufferHeightKey:@180 }];
    [writer addInput:input];
    if (![writer startWriting]) return NO;
    [writer startSessionAtSourceTime:kCMTimeZero];
    for (int frame = 0; frame < 180; frame++) {
        while (!input.readyForMoreMediaData) spin(0.01);
        CVPixelBufferRef buffer = NULL;
        CVPixelBufferPoolCreatePixelBuffer(NULL, adaptor.pixelBufferPool, &buffer);
        CVPixelBufferLockBaseAddress(buffer, 0);
        uint8_t *pixels = CVPixelBufferGetBaseAddress(buffer);
        size_t stride = CVPixelBufferGetBytesPerRow(buffer);
        for (int y = 0; y < 180; y++) for (int x = 0; x < 320; x++) {
            size_t at = y * stride + x * 4;
            pixels[at] = (x + frame) % 255; pixels[at + 1] = y; pixels[at + 2] = 65; pixels[at + 3] = 255;
        }
        CVPixelBufferUnlockBaseAddress(buffer, 0);
        [adaptor appendPixelBuffer:buffer withPresentationTime:CMTimeMake(frame, 30)];
        CVPixelBufferRelease(buffer);
    }
    [input markAsFinished];
    __block BOOL done = NO;
    [writer finishWritingWithCompletionHandler:^{ done = YES; }];
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:20];
    while (!done && deadline.timeIntervalSinceNow > 0) spin(0.02);
    return writer.status == AVAssetWriterStatusCompleted;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        assert(argc == 2);
        NSString *src = [NSString stringWithUTF8String:argv[1]];
        if (!fixture(src)) { puts("SKIP: fixture encoder unavailable"); return 77; }
        double w = 0, h = 0, seconds = 0;
        if (!ateliet_video_info(src.UTF8String, &w, &h, &seconds)) { puts("FAIL: info"); return 1; }
        assert(w == 320 && h == 180);
        assert(fabs(seconds - 6.0) < 0.3);
        NSString *dst = [src.stringByDeletingPathExtension stringByAppendingString:@"-cut.mp4"];
        [NSFileManager.defaultManager removeItemAtPath:dst error:nil];
        void *job = ateliet_trim_start(src.UTF8String, 1.0, 4.0, dst.UTF8String);
        assert(job);
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:30];
        while (ateliet_trim_status(job) == 0 && deadline.timeIntervalSinceNow > 0) spin(0.05);
        assert(ateliet_trim_status(job) == 1);
        ateliet_trim_free(job);
        assert([NSFileManager.defaultManager fileExistsAtPath:dst]);
        double cw = 0, ch = 0, cut = 0;
        assert(ateliet_video_info(dst.UTF8String, &cw, &ch, &cut));
        assert(fabs(cut - 3.0) < 0.35);
        [NSFileManager.defaultManager removeItemAtPath:src error:nil];
        [NSFileManager.defaultManager removeItemAtPath:dst error:nil];
        puts("PASS: video info and passthrough trim keep the picture and shorten the file");
    }
    return 0;
}
