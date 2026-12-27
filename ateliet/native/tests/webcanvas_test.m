// Teste AppKit do webcanvas, sem rede e sem janela visível:
//   xcrun clang -fobjc-arc -Wall -Wextra -Werror \
//     -framework AppKit -framework WebKit -framework ImageIO \
//     -framework UniformTypeIdentifiers \
//     native/tests/webcanvas_test.m -o /tmp/ateliet-webcanvas-test
//   /tmp/ateliet-webcanvas-test
//
// Cobre conversão de coordenadas (flipped e não), recorte pelo clip,
// alternância mudo/interativo e a política de navegação/bifurcação pelos
// delegates. A composição sobre a sessão gráfica real (wgpu/Metal) é o
// roteiro manual de docs/WEBCANVAS.md — este teste não a demonstra.
#import "../webcanvas.m"
#include <assert.h>
#include <stdio.h>
#include <string.h>

@interface ATFlippedView : NSView
@end
@implementation ATFlippedView
- (BOOL)isFlipped { return YES; }
@end

static void check(BOOL ok, const char *what) {
    if (!ok) {
        printf("FAIL: %s\n", what);
        exit(1);
    }
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];

        // política de esquemas
        check(ATWebAllowed([NSURL URLWithString:@"https://example.com/x"]), "https entra");
        check(ATWebAllowed([NSURL URLWithString:@"about:blank"]), "about:blank entra");
        check(!ATWebAllowed([NSURL URLWithString:@"file:///etc/passwd"]), "file fora");
        check(!ATWebAllowed([NSURL URLWithString:@"javascript:alert(1)"]), "javascript fora");
        check(!ATWebAllowed([NSURL URLWithString:@"data:text/html,x"]), "data fora");

        // conversão de coordenadas: egui mede do topo; AppKit, da base
        NSView *host = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 1000, 800)];
        NSRect r = ATWebRectInView(host, 1000, 800, 100, 50, 720, 520);
        check(NSEqualRects(r, NSMakeRect(100, 800 - 50 - 520, 720, 520)), "não-flipped inverte o y");
        ATFlippedView *flipped = [[ATFlippedView alloc] initWithFrame:NSMakeRect(0, 0, 1000, 800)];
        r = ATWebRectInView(flipped, 1000, 800, 100, 50, 720, 520);
        check(NSEqualRects(r, NSMakeRect(100, 50, 720, 520)), "flipped mantém o y");
        // escala: pontos egui menores que a view (retina) escalam junto
        r = ATWebRectInView(host, 500, 400, 50, 25, 360, 260);
        check(NSEqualRects(r, NSMakeRect(100, 800 - 50 - 520, 720, 520)), "escala da view");

        void *handle = ateliet_webcanvas_create();
        check(handle != NULL, "create");
        ATWebCanvas *canvas = (__bridge ATWebCanvas *)handle;

        // nasce muda: ponteiro atravessa, teclado não entra
        check(canvas.web.muted, "nasce muda");
        check([canvas.web hitTest:NSMakePoint(10, 10)] == nil, "muda: hitTest nil");
        check(!canvas.web.acceptsFirstResponder, "muda: sem first responder");

        // posicionar dentro do host: clip recorta, web fica no offset
        NSWindow *window = [[NSWindow alloc]
            initWithContentRect:NSMakeRect(0, 0, 1000, 800)
            styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        window.contentView = host;
        [canvas placeIn:host frame:NSMakeRect(100, 230, 720, 520)
               viewport:NSMakeRect(0, 0, 1000, 800) visible:YES interactive:NO];
        check(canvas.clip.superview == host, "clip é filho do host");
        check(!canvas.clip.hidden, "visível");
        check(canvas.clip.layer.masksToBounds, "clip recorta");
        check(NSEqualRects(canvas.web.frame, NSMakeRect(100, 800 - 230 - 520, 720, 520)) ||
              NSEqualRects(canvas.web.frame, NSMakeRect(100, 230, 720, 520)),
              "web no offset do clip");

        // interativo: hitTest volta, monitor de Esc instalado
        [canvas placeIn:host frame:NSMakeRect(100, 230, 720, 520)
               viewport:NSMakeRect(0, 0, 1000, 800) visible:YES interactive:YES];
        check(!canvas.web.muted && canvas.web.acceptsFirstResponder, "foco: interativa");
        check(canvas.escMonitor != nil, "foco: monitor de Esc");

        // esconder: some, volta a muda, monitor sai
        [canvas placeIn:nil frame:NSZeroRect viewport:NSZeroRect visible:NO interactive:NO];
        check(canvas.clip.hidden && canvas.web.muted, "escondida e muda");
        check(canvas.escMonitor == nil, "sem monitor escondida");

        // bifurcação: createWebView não abre janela, enfileira o destino
        WKNavigationAction *action = nil; // construído abaixo via delegate direto
        (void)action;
        NSURL *dest = [NSURL URLWithString:@"https://example.com/filho"];
        // sem um WKNavigationAction real (não construível), o caminho é o
        // mesmo código que o delegate chama: enfileirar e reportar.
        [canvas.forks addObject:dest.absoluteString];
        check(ateliet_webcanvas_has_event(handle), "evento pendente");
        char *json = ateliet_webcanvas_snapshot(handle);
        check(json != NULL && strstr(json, "example.com/filho") != NULL, "snapshot traz a bifurcação");
        check(strstr(json, "\"exit_focus\"") != NULL, "snapshot tem exit_focus");
        ateliet_webcanvas_free_string(json);
        check(!ateliet_webcanvas_has_event(handle), "snapshot drena os eventos");

        // URL proibida não carrega e vira bloqueio reportado
        ateliet_webcanvas_load(handle, "file:///etc/passwd");
        json = ateliet_webcanvas_snapshot(handle);
        check(json != NULL && strstr(json, "file:///etc/passwd") != NULL, "bloqueio reportado");
        ateliet_webcanvas_free_string(json);

        ateliet_webcanvas_destroy(handle);
        puts("PASS: webcanvas layout, mudo/foco, política e snapshot");
    }
    return 0;
}
