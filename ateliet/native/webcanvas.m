// webcanvas: uma WKWebView por quadro vivo, filha da janela do eframe.
//
// Mesmo padrão de `inline_video.m`: nenhum pixel atravessa a FFI. O Rust
// manda retângulos, visibilidade e comandos; daqui volta um snapshot JSON
// pequeno (título, URL, estado, bifurcações pedidas, bloqueios) e, quando
// uma miniatura fica pronta, o caminho de um PNG temporário.
//
// Fora do modo foco a view é muda: `hitTest:` devolve nil e o ponteiro
// atravessa para o canvas do egui (selecionar, arrastar, pan, zoom). No
// modo foco ela vira interativa, toma o first responder e um monitor local
// de `Esc` garante a saída mesmo se a página segurar o teclado.
//
// Política (a mesma de `ateliet_core::webcanvas`, defesa em profundidade):
// só http/https/about:blank; downloads, câmera, microfone e upload de
// arquivo negados; sessão persistente padrão do WebKit (cookies ficam).
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <stdbool.h>

// comandos do Rust (espelham src/webcanvas_ui/native.rs)
enum {
    ATWebCmdBack = 1,
    ATWebCmdForward = 2,
    ATWebCmdReload = 3,
    ATWebCmdStop = 4,
};

static BOOL ATWebAllowed(NSURL *url) {
    if (!url) return NO;
    if ([url.absoluteString isEqualToString:@"about:blank"]) return YES;
    NSString *scheme = url.scheme.lowercaseString;
    return ([scheme isEqualToString:@"http"] || [scheme isEqualToString:@"https"]) && url.host.length > 0;
}

// A WKWebView que sabe ficar muda. Sem isto, fora do modo foco ela
// engoliria clique, roda e cursor que pertencem ao canvas.
@interface ATWebFrameView : WKWebView
@property(nonatomic) BOOL muted;
@end

@implementation ATWebFrameView
- (NSView *)hitTest:(NSPoint)point {
    return self.muted ? nil : [super hitTest:point];
}
- (BOOL)acceptsFirstResponder {
    return !self.muted;
}
- (void)resetCursorRects {
    if (!self.muted) [super resetCursorRects];
}
@end

@interface ATWebCanvas : NSObject <WKNavigationDelegate, WKUIDelegate>
// O recorte: vive dentro da janela, no retângulo visível do canvas, para
// um quadro que sai da área ser cortado em vez de cobrir as barras.
@property(nonatomic, strong) NSView *clip;
@property(nonatomic, strong) ATWebFrameView *web;
@property(nonatomic, strong) NSMutableArray<NSString *> *forks;
@property(nonatomic, strong) NSMutableArray<NSString *> *blocked;
@property(nonatomic, copy) NSString *error;
@property(nonatomic, copy) NSString *thumbnail;
@property(nonatomic) BOOL crashed;
@property(nonatomic) BOOL exitFocus;
@property(nonatomic) BOOL interactive;
@property(nonatomic, strong) id escMonitor;
@property(nonatomic) NSUInteger snapshotGen;
@end

@implementation ATWebCanvas

- (instancetype)init {
    if (!(self = [super init])) return nil;
    _forks = [NSMutableArray array];
    _blocked = [NSMutableArray array];
    _error = @"";

    WKWebViewConfiguration *config = [[WKWebViewConfiguration alloc] init];
    // Sessão persistente padrão: cookies e login sobrevivem entre aberturas.
    config.websiteDataStore = WKWebsiteDataStore.defaultDataStore;
    config.preferences.javaScriptCanOpenWindowsAutomatically = NO;
    config.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeAll;
    // Sem customUserAgent: o padrão do WebKit é o de Safari e é o que os
    // sites esperam; só anexamos quem somos.
    config.applicationNameForUserAgent = @"ateliet/webcanvas";

    _web = [[ATWebFrameView alloc] initWithFrame:NSZeroRect configuration:config];
    _web.navigationDelegate = self;
    _web.UIDelegate = self;
    _web.muted = YES;
    // O deslize de dois dedos é pan do canvas, não voltar/avançar.
    _web.allowsBackForwardNavigationGestures = NO;
    _web.allowsLinkPreview = NO;

    _clip = [[NSView alloc] initWithFrame:NSZeroRect];
    _clip.wantsLayer = YES;
    _clip.layer.masksToBounds = YES;
    _clip.hidden = YES;
    [_clip addSubview:_web];
    return self;
}

- (void)dealloc {
    [self removeEscMonitor];
}

- (void)loadURL:(NSString *)text {
    NSURL *url = [NSURL URLWithString:text ?: @""];
    if (!ATWebAllowed(url)) {
        if (text.length) [self.blocked addObject:text];
        return;
    }
    self.error = @"";
    self.crashed = NO;
    [self.web loadRequest:[NSURLRequest requestWithURL:url]];
}

- (void)command:(int)command {
    switch (command) {
        case ATWebCmdBack: if (self.web.canGoBack) [self.web goBack]; break;
        case ATWebCmdForward: if (self.web.canGoForward) [self.web goForward]; break;
        case ATWebCmdReload:
            self.error = @"";
            self.crashed = NO;
            if (self.web.URL) [self.web reload];
            break;
        case ATWebCmdStop: [self.web stopLoading]; break;
        default: break;
    }
}

// ── modo foco: entrar, sair, e a saída que a página não engole ───────────

- (void)installEscMonitor {
    if (self.escMonitor) return;
    __weak ATWebCanvas *weakSelf = self;
    // Monitor local roda antes da cadeia de respondedores: é a saída
    // confiável. O preço, registrado em docs/WEBCANVAS.md: no modo foco,
    // Esc não fecha modal da própria página — ele volta ao canvas.
    self.escMonitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown
        handler:^NSEvent *(NSEvent *event) {
            ATWebCanvas *strongSelf = weakSelf;
            if (strongSelf.interactive && event.keyCode == 53) { // Esc
                strongSelf.exitFocus = YES;
                return nil;
            }
            return event;
        }];
}

- (void)removeEscMonitor {
    if (self.escMonitor) {
        [NSEvent removeMonitor:self.escMonitor];
        self.escMonitor = nil;
    }
}

- (void)resignIfNeeded:(NSView *)fallback {
    NSWindow *window = self.web.window;
    NSResponder *first = window.firstResponder;
    if (window && [first isKindOfClass:NSView.class] &&
        [(NSView *)first isDescendantOf:self.web]) {
        [window makeFirstResponder:fallback];
    }
}

// `frame` é o corpo do quadro, `viewport` a área visível do canvas, ambos
// já convertidos para as coordenadas da view do eframe. Esconder devolve o
// teclado ao canvas: uma view escondida com first responder some com as
// teclas.
- (void)placeIn:(NSView *)host frame:(NSRect)frame viewport:(NSRect)viewport
        visible:(BOOL)visible interactive:(BOOL)interactive {
    if (!visible || !host) {
        [self resignIfNeeded:host];
        [self removeEscMonitor];
        self.interactive = NO;
        self.web.muted = YES;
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
    // O clip é uma view comum (origem embaixo) dentro da view do eframe,
    // que pode ser flipped: a distância do topo vira distância da base.
    CGFloat dx = frame.origin.x - viewport.origin.x;
    CGFloat dy = frame.origin.y - viewport.origin.y;
    if (host.isFlipped != self.clip.isFlipped) dy = viewport.size.height - dy - frame.size.height;
    NSRect local = NSMakeRect(dx, dy, frame.size.width, frame.size.height);
    if (!NSEqualRects(local, self.web.frame)) self.web.frame = local;

    BOOL wasInteractive = self.interactive;
    self.interactive = interactive;
    self.web.muted = !interactive;
    if (interactive && !wasInteractive) {
        [self installEscMonitor];
        [host.window makeFirstResponder:self.web];
        [host.window invalidateCursorRectsForView:self.web];
    } else if (!interactive && wasInteractive) {
        [self removeEscMonitor];
        [self resignIfNeeded:host];
        [host.window invalidateCursorRectsForView:self.web];
    }
}

// ── miniatura ────────────────────────────────────────────────────────────

// Assíncrona e fora do gesto: captura, codifica PNG em segundo plano e
// entrega o caminho no snapshot. Geração nova invalida a anterior.
- (void)requestThumbnail {
    if (NSIsEmptyRect(self.web.bounds)) return;
    NSUInteger gen = ++self.snapshotGen;
    WKSnapshotConfiguration *config = [[WKSnapshotConfiguration alloc] init];
    config.rect = self.web.bounds;
    config.snapshotWidth = @480;
    config.afterScreenUpdates = NO;
    __weak ATWebCanvas *weakSelf = self;
    [self.web takeSnapshotWithConfiguration:config
        completionHandler:^(NSImage *image, NSError *error) {
            if (!image || error) return;
            CGImageRef cg = [image CGImageForProposedRect:NULL context:nil hints:nil];
            if (!cg) return;
            CGImageRetain(cg);
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
                NSString *name = [NSString stringWithFormat:@"ateliet-webcanvas-%lu-%u.png",
                    (unsigned long)gen, arc4random()];
                NSString *path = [NSTemporaryDirectory() stringByAppendingPathComponent:name];
                NSURL *out = [NSURL fileURLWithPath:path];
                CGImageDestinationRef dest = CGImageDestinationCreateWithURL(
                    (__bridge CFURLRef)out, (__bridge CFStringRef)UTTypePNG.identifier, 1, NULL);
                BOOL ok = NO;
                if (dest) {
                    CGImageDestinationAddImage(dest, cg, NULL);
                    ok = CGImageDestinationFinalize(dest);
                    CFRelease(dest);
                }
                CGImageRelease(cg);
                if (!ok) return;
                dispatch_async(dispatch_get_main_queue(), ^{
                    ATWebCanvas *strongSelf = weakSelf;
                    if (strongSelf && strongSelf.snapshotGen == gen) {
                        strongSelf.thumbnail = path;
                    } else {
                        [NSFileManager.defaultManager removeItemAtPath:path error:nil];
                    }
                });
            });
        }];
}

// ── navegação: política, bifurcação, erros ───────────────────────────────

- (void)webView:(WKWebView *)webView
    decidePolicyForNavigationAction:(WKNavigationAction *)action
    decisionHandler:(void (^)(WKNavigationActionPolicy))decisionHandler {
    NSURL *url = action.request.URL;
    if (!ATWebAllowed(url)) {
        if (url.absoluteString.length) [self.blocked addObject:url.absoluteString];
        decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    if (action.shouldPerformDownload) {
        [self.blocked addObject:url.absoluteString];
        decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    // Cmd+clique num link do quadro principal bifurca, mesmo quando o
    // WebKit não o trata como janela nova. (Option+clique é download no
    // WebKit e cai no bloqueio acima; ver docs/WEBCANVAS.md.)
    BOOL cmdClick = (action.modifierFlags & NSEventModifierFlagCommand) != 0 &&
                    action.navigationType == WKNavigationTypeLinkActivated &&
                    action.targetFrame.isMainFrame;
    if (cmdClick) {
        [self.forks addObject:url.absoluteString];
        decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    decisionHandler(WKNavigationActionPolicyAllow);
}

- (void)webView:(WKWebView *)webView
    decidePolicyForNavigationResponse:(WKNavigationResponse *)response
    decisionHandler:(void (^)(WKNavigationResponsePolicy))decisionHandler {
    NSURL *url = response.response.URL;
    if (!ATWebAllowed(url) || !response.canShowMIMEType) {
        if (url.absoluteString.length) [self.blocked addObject:url.absoluteString];
        decisionHandler(WKNavigationResponsePolicyCancel);
        return;
    }
    decisionHandler(WKNavigationResponsePolicyAllow);
}

// target=_blank e window.open: sem janela nova — o destino vira pedido de
// quadro filho ao lado do pai. Devolver nil faz window.open() retornar
// null na página (registrado; OAuth em popup fica fora do MVP).
- (WKWebView *)webView:(WKWebView *)webView
    createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
    forNavigationAction:(WKNavigationAction *)action
    windowFeatures:(WKWindowFeatures *)windowFeatures {
    NSURL *url = action.request.URL;
    if (ATWebAllowed(url)) [self.forks addObject:url.absoluteString];
    else if (url.absoluteString.length) [self.blocked addObject:url.absoluteString];
    return nil;
}

- (void)webView:(WKWebView *)webView
    navigationAction:(WKNavigationAction *)action didBecomeDownload:(WKDownload *)download {
    [download cancel:nil];
}
- (void)webView:(WKWebView *)webView
    navigationResponse:(WKNavigationResponse *)response didBecomeDownload:(WKDownload *)download {
    [download cancel:nil];
}

- (void)noteFailure:(NSError *)error {
    if (error.code == NSURLErrorCancelled) return;
    self.error = error.localizedDescription ?: @"não foi possível carregar a página";
}
- (void)webView:(WKWebView *)webView didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self noteFailure:error];
}
- (void)webView:(WKWebView *)webView didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self noteFailure:error];
}
- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    self.error = @"";
    self.crashed = NO;
}
- (void)webViewWebContentProcessDidTerminate:(WKWebView *)webView {
    self.crashed = YES;
    self.error = @"a página parou de responder";
}

// ── permissões e painéis: negados, sem modal nativo ──────────────────────

- (void)webView:(WKWebView *)webView
    requestMediaCapturePermissionForOrigin:(WKSecurityOrigin *)origin
    initiatedByFrame:(WKFrameInfo *)frame
    type:(WKMediaCaptureType)type
    decisionHandler:(void (^)(WKPermissionDecision))decisionHandler {
    [self.blocked addObject:@"câmera/microfone"];
    decisionHandler(WKPermissionDecisionDeny);
}

- (void)webView:(WKWebView *)webView
    runJavaScriptAlertPanelWithMessage:(NSString *)message
    initiatedByFrame:(WKFrameInfo *)frame
    completionHandler:(void (^)(void))completionHandler {
    completionHandler();
}
- (void)webView:(WKWebView *)webView
    runJavaScriptConfirmPanelWithMessage:(NSString *)message
    initiatedByFrame:(WKFrameInfo *)frame
    completionHandler:(void (^)(BOOL))completionHandler {
    completionHandler(NO);
}
- (void)webView:(WKWebView *)webView
    runJavaScriptTextInputPanelWithPrompt:(NSString *)prompt
    defaultText:(NSString *)defaultText
    initiatedByFrame:(WKFrameInfo *)frame
    completionHandler:(void (^)(NSString *))completionHandler {
    completionHandler(nil);
}
- (void)webView:(WKWebView *)webView
    runOpenPanelWithParameters:(WKOpenPanelParameters *)parameters
    initiatedByFrame:(WKFrameInfo *)frame
    completionHandler:(void (^)(NSArray<NSURL *> *))completionHandler {
    [self.blocked addObject:@"envio de arquivo"];
    completionHandler(nil);
}

// ── snapshot para o Rust ─────────────────────────────────────────────────

- (BOOL)hasEvent {
    return self.forks.count > 0 || self.blocked.count > 0 ||
           self.thumbnail.length > 0 || self.exitFocus || self.crashed;
}

- (NSString *)snapshotJSON {
    NSDictionary *dict = @{
        @"url": self.web.URL.absoluteString ?: @"",
        @"title": self.web.title ?: @"",
        @"loading": @(self.web.isLoading),
        @"can_back": @(self.web.canGoBack),
        @"can_forward": @(self.web.canGoForward),
        @"error": self.error ?: @"",
        @"forks": [self.forks copy],
        @"blocked": [self.blocked copy],
        @"thumbnail": self.thumbnail ?: @"",
        @"crashed": @(self.crashed),
        @"exit_focus": @(self.exitFocus),
    };
    [self.forks removeAllObjects];
    [self.blocked removeAllObjects];
    self.thumbnail = nil;
    self.exitFocus = NO;
    NSData *data = [NSJSONSerialization dataWithJSONObject:dict options:0 error:nil];
    return data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"{}";
}

- (void)stop {
    [self removeEscMonitor];
    [self resignIfNeeded:nil];
    [self.web stopLoading];
    self.web.navigationDelegate = nil;
    self.web.UIDelegate = nil;
    [self.clip removeFromSuperview];
}

@end

// ── FFI ──────────────────────────────────────────────────────────────────

void *ateliet_webcanvas_create(void) {
    NSCAssert(NSThread.isMainThread, @"webcanvas must run on the main thread");
    return (__bridge_retained void *)[[ATWebCanvas alloc] init];
}

void ateliet_webcanvas_load(void *handle, const char *url) {
    ATWebCanvas *canvas = (__bridge ATWebCanvas *)handle;
    if (!canvas || !url) return;
    [canvas loadURL:[NSString stringWithUTF8String:url]];
}

void ateliet_webcanvas_command(void *handle, int command) {
    ATWebCanvas *canvas = (__bridge ATWebCanvas *)handle;
    [canvas command:command];
}

static NSRect ATWebRectInView(NSView *host, double sw, double sh,
                              double x, double y, double w, double h) {
    NSRect bounds = host.bounds;
    double sx = bounds.size.width / sw, sy = bounds.size.height / sh;
    double top = host.isFlipped ? NSMinY(bounds) + y * sy : NSMaxY(bounds) - (y + h) * sy;
    return NSMakeRect(NSMinX(bounds) + x * sx, top, MAX(0, w * sx), MAX(0, h * sy));
}

void ateliet_webcanvas_place(void *handle, void *view, double sw, double sh,
                             double x, double y, double w, double h,
                             double cx, double cy, double cw, double ch,
                             bool visible, bool interactive) {
    ATWebCanvas *canvas = (__bridge ATWebCanvas *)handle;
    NSView *host = (__bridge NSView *)view;
    if (!canvas) return;
    if (!host || sw <= 0 || sh <= 0) {
        [canvas placeIn:nil frame:NSZeroRect viewport:NSZeroRect visible:NO interactive:NO];
        return;
    }
    NSRect frame = ATWebRectInView(host, sw, sh, x, y, w, h);
    NSRect viewport = ATWebRectInView(host, sw, sh, cx, cy, cw, ch);
    BOOL shown = visible && host.window.isVisible && !host.window.isMiniaturized;
    [canvas placeIn:host frame:frame viewport:viewport visible:shown interactive:interactive];
}

void ateliet_webcanvas_snapshot_request(void *handle) {
    ATWebCanvas *canvas = (__bridge ATWebCanvas *)handle;
    [canvas requestThumbnail];
}

bool ateliet_webcanvas_has_event(void *handle) {
    ATWebCanvas *canvas = (__bridge ATWebCanvas *)handle;
    return canvas ? canvas.hasEvent : false;
}

char *ateliet_webcanvas_snapshot(void *handle) {
    ATWebCanvas *canvas = (__bridge ATWebCanvas *)handle;
    if (!canvas) return NULL;
    const char *utf8 = canvas.snapshotJSON.UTF8String;
    return utf8 ? strdup(utf8) : NULL;
}

void ateliet_webcanvas_free_string(char *value) {
    free(value);
}

void ateliet_webcanvas_destroy(void *handle) {
    ATWebCanvas *canvas = (__bridge_transfer ATWebCanvas *)handle;
    [canvas stop];
    canvas = nil;
}
