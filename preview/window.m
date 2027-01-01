/* window.m - the window calls of include/win.h on macOS: every window of the app is an AppKit window that
 * shows the app's pixels, one app pixel per point. There is no run loop of its own: the Mac's events are taken
 * while the app waits for one. With MEOAPP_PREVIEW_SHOT nothing is shown: the first window's picture is
 * written to that PNG file once the app has settled, and the program ends. */
#import <AppKit/AppKit.h>
#import <ImageIO/ImageIO.h>
#import <QuartzCore/QuartzCore.h>
#include "win.h"
#include "preview.h"

#define MAX_WINS 8                  /* as many as one app may have on the system */
#define QUEUE 128
#define SETTLE_MS 600               /* --shot: this long without a new picture, */
#define SETTLE_MAX_MS 3000          /* or this long after the first one for an app that keeps drawing */

unsigned millis(void);

@interface PreviewView : NSView
@property int winId;
@end

static struct pwin {
    bool used, resizable, presented;
    int w, h;
    uint32_t *px;
    struct win_event ev[QUEUE];
    int head, count;
    NSWindow *__strong window;
    PreviewView *__strong view;
} wins[MAX_WINS];

static unsigned first_present, last_present;
static char clip[65536];
static int clip_len;

static struct pwin *find(int id) { return id > 0 && id <= MAX_WINS && wins[id - 1].used ? &wins[id - 1] : NULL; }
static const char *shot_path(void) { return getenv("MEOAPP_PREVIEW_SHOT"); }

static void push(int id, struct win_event e)
{
    struct pwin *p = find(id);
    if (!p || p->count == QUEUE) return;
    p->ev[(p->head + p->count++) % QUEUE] = e;
}

static CGImageRef picture(const struct pwin *p)
{
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    NSData *bytes = [NSData dataWithBytes:p->px length:(size_t)p->w * p->h * 4];
    CGDataProviderRef data = CGDataProviderCreateWithCFData((__bridge CFDataRef)bytes);
    CGImageRef image = CGImageCreate(p->w, p->h, 8, 32, (size_t)p->w * 4, space,
                                     (CGBitmapInfo)kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little,
                                     data, NULL, false, kCGRenderingIntentDefault);
    CGDataProviderRelease(data);
    CGColorSpaceRelease(space);
    return image;
}

/* --input: steps separated by ';' ("click X Y", "type TEXT", "key NAME"), given to the first window's view as
 * the events a Mac sends, one step each time the app has settled. False when there is none left. */
static bool next_input(void)
{
    static NSMutableArray<NSString *> *steps;
    if (!steps) {
        const char *script = getenv("MEOAPP_PREVIEW_INPUT");
        steps = [[@(script ? script : "") componentsSeparatedByString:@";"] mutableCopy];
    }
    struct pwin *p = find(1);
    while (steps.count) {
        NSString *step = [steps.firstObject stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
        [steps removeObjectAtIndex:0];
        if (!step.length || !p || !p->view) continue;
        NSArray<NSString *> *word = [step componentsSeparatedByString:@" "];
        NSInteger window = p->window.windowNumber;
        if ([word[0] isEqualToString:@"click"] && word.count == 3) {
            NSPoint at = NSMakePoint(word[1].intValue + 0.5, p->h - word[2].intValue - 0.5);    /* a Mac counts from below */
            for (NSNumber *type in @[ @(NSEventTypeLeftMouseDown), @(NSEventTypeLeftMouseUp) ]) {
                NSEvent *e = [NSEvent mouseEventWithType:type.integerValue location:at modifierFlags:0 timestamp:0
                                            windowNumber:window context:nil eventNumber:0 clickCount:1 pressure:1];
                if (e.type == NSEventTypeLeftMouseDown) [p->view mouseDown:e];
                else [p->view mouseUp:e];
            }
            return true;
        }
        static const struct { const char *name; unsigned short code; const char *chars; } keys[] = {
            { "enter", 36, "\r" }, { "tab", 48, "\t" }, { "esc", 53, "\x1b" }, { "backspace", 51, "\x7f" },
            { "left", 123, "" }, { "right", 124, "" }, { "up", 126, "" }, { "down", 125, "" },
        };
        NSString *text = nil;
        unsigned short code = 0;
        if ([word[0] isEqualToString:@"type"] && step.length > 5) text = [step substringFromIndex:5];
        else if ([word[0] isEqualToString:@"key"] && word.count == 2)
            for (size_t i = 0; i < sizeof(keys) / sizeof(keys[0]); i++)
                if ([word[1] isEqualToString:@(keys[i].name)]) { text = @(keys[i].chars); code = keys[i].code; }
        if (!text) {
            fprintf(stderr, "preview: unknown input step: %s\n", step.UTF8String);
            exit(2);
        }
        for (int down = 1; down >= 0; down--) {
            NSEvent *e = [NSEvent keyEventWithType:down ? NSEventTypeKeyDown : NSEventTypeKeyUp location:NSZeroPoint
                                     modifierFlags:0 timestamp:0 windowNumber:window context:nil characters:text
                       charactersIgnoringModifiers:text isARepeat:NO keyCode:code ? code : 255];
            if (down) [p->view keyDown:e];
            else [p->view keyUp:e];
        }
        return true;
    }
    return false;
}

static void write_shot(void)
{
    if (next_input()) {                     /* the picture waits until the app has answered */
        first_present = last_present = millis();
        return;
    }
    for (int i = 0; i < MAX_WINS; i++) {
        if (!wins[i].used || !wins[i].presented) continue;
        CGImageRef image = picture(&wins[i]);
        NSURL *url = [NSURL fileURLWithPath:@(shot_path())];
        CGImageDestinationRef out = CGImageDestinationCreateWithURL((__bridge CFURLRef)url, CFSTR("public.png"), 1, NULL);
        bool ok = false;
        if (out) {
            CGImageDestinationAddImage(out, image, NULL);
            ok = CGImageDestinationFinalize(out);
            CFRelease(out);
        }
        CGImageRelease(image);
        if (!ok) fprintf(stderr, "preview: cannot write %s\n", shot_path());
        exit(ok ? 0 : 1);
    }
}

static uint8_t mods_of(NSEventModifierFlags f)
{
    /* Command stands for Ctrl as well, so that shortcuts work as a Mac user types them */
    return (f & NSEventModifierFlagShift ? WIN_MOD_SHIFT : 0)
         | (f & (NSEventModifierFlagControl | NSEventModifierFlagCommand) ? WIN_MOD_CTRL : 0)
         | (f & NSEventModifierFlagOption ? WIN_MOD_ALT : 0);
}

@implementation PreviewView
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstResponder { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)e { return YES; }

- (void)mouse:(NSEvent *)e type:(int)type button:(int)button
{
    NSPoint at = [self convertPoint:e.locationInWindow fromView:nil];
    struct win_event ev = { .type = type, .button = button, .mods = mods_of(e.modifierFlags),
                            .x = (int)floor(at.x), .y = (int)floor(at.y) };
    if (type == WIN_EV_MOUSE_DOWN) ev.key = e.clickCount == 2 ? 2 : 1;
    push(self.winId, ev);
}
- (void)mouseDown:(NSEvent *)e { [self mouse:e type:WIN_EV_MOUSE_DOWN button:1]; }
- (void)mouseUp:(NSEvent *)e { [self mouse:e type:WIN_EV_MOUSE_UP button:1]; }
- (void)rightMouseDown:(NSEvent *)e { [self mouse:e type:WIN_EV_MOUSE_DOWN button:2]; }
- (void)rightMouseUp:(NSEvent *)e { [self mouse:e type:WIN_EV_MOUSE_UP button:2]; }
- (void)mouseDragged:(NSEvent *)e { [self mouse:e type:WIN_EV_MOUSE_MOVE button:0]; }
- (void)mouseMoved:(NSEvent *)e { [self mouse:e type:WIN_EV_MOUSE_MOVE button:0]; }
- (void)mouseExited:(NSEvent *)e { push(self.winId, (struct win_event){ .type = WIN_EV_MOUSE_LEAVE }); }

- (void)updateTrackingAreas
{
    [super updateTrackingAreas];
    for (NSTrackingArea *a in self.trackingAreas) [self removeTrackingArea:a];
    [self addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseMoved | NSTrackingMouseEnteredAndExited | NSTrackingActiveAlways | NSTrackingInVisibleRect
        owner:self userInfo:nil]];
}

- (void)scrollWheel:(NSEvent *)e
{
    static double pending;
    pending += e.hasPreciseScrollingDeltas ? e.scrollingDeltaY / 16 : e.scrollingDeltaY;
    int lines = (int)pending;
    if (!lines) return;
    pending -= lines;
    push(self.winId, (struct win_event){ .type = WIN_EV_SCROLL, .y = lines });
}

- (void)key:(NSEvent *)e down:(BOOL)down
{
    static const struct { unsigned short mac; uint32_t key; } special[] = {
        { 51, WK_BACKSPACE }, { 48, WK_TAB }, { 36, WK_ENTER }, { 76, WK_ENTER }, { 53, WK_ESC },
        { 117, WK_DELETE }, { 123, WK_LEFT }, { 124, WK_RIGHT }, { 126, WK_UP }, { 125, WK_DOWN },
        { 115, WK_HOME }, { 119, WK_END }, { 116, WK_PGUP }, { 121, WK_PGDN },
        { 122, WK_F1 }, { 120, WK_F1 + 1 }, { 99, WK_F1 + 2 }, { 118, WK_F1 + 3 }, { 96, WK_F1 + 4 },
        { 97, WK_F1 + 5 }, { 98, WK_F1 + 6 }, { 100, WK_F1 + 7 }, { 101, WK_F1 + 8 }, { 109, WK_F1 + 9 },
        { 103, WK_F1 + 10 }, { 111, WK_F1 + 11 },
    };
    struct win_event ev = { .type = WIN_EV_KEY, .mods = mods_of(e.modifierFlags), .down = down };
    for (size_t i = 0; i < sizeof(special) / sizeof(special[0]); i++)
        if (special[i].mac == e.keyCode) { ev.key = special[i].key; push(self.winId, ev); return; }
    if (ev.mods & (WIN_MOD_CTRL | WIN_MOD_ALT)) {
        NSString *plain = e.charactersIgnoringModifiers.lowercaseString;
        if (plain.length && [plain characterAtIndex:0] < 128) { ev.key = [plain characterAtIndex:0]; push(self.winId, ev); }
        return;
    }
    if (!down) return;
    NSData *utf32 = [e.characters dataUsingEncoding:NSUTF32LittleEndianStringEncoding];
    const uint32_t *ch = utf32.bytes;
    for (size_t i = 0; i < utf32.length / 4; i++)
        if (ch[i] >= 32 && ch[i] != 127) push(self.winId, (struct win_event){ .type = WIN_EV_CHAR, .ch = ch[i] });
}
- (void)keyDown:(NSEvent *)e { [self key:e down:YES]; }
- (void)keyUp:(NSEvent *)e { [self key:e down:NO]; }
@end

static void resize_buffer(struct pwin *p, int w, int h)
{
    free(p->px);
    p->px = calloc((size_t)w * h, 4);
    if (!p->px) abort();
    p->w = w;
    p->h = h;
}

@interface PreviewDelegate : NSObject <NSWindowDelegate>
@property int winId;
@end

@implementation PreviewDelegate
- (BOOL)windowShouldClose:(NSWindow *)w { push(self.winId, (struct win_event){ .type = WIN_EV_CLOSE }); return NO; }
- (void)windowDidBecomeKey:(NSNotification *)n { push(self.winId, (struct win_event){ .type = WIN_EV_FOCUS, .down = 1 }); }
- (void)windowDidResignKey:(NSNotification *)n { push(self.winId, (struct win_event){ .type = WIN_EV_FOCUS }); }
- (void)windowDidResize:(NSNotification *)n
{
    struct pwin *p = find(self.winId);
    if (!p) return;
    NSSize s = p->view.bounds.size;
    if ((int)s.width == p->w && (int)s.height == p->h) return;
    resize_buffer(p, (int)s.width, (int)s.height);
    push(self.winId, (struct win_event){ .type = WIN_EV_RESIZE, .x = p->w, .y = p->h });
}
@end

static PreviewDelegate *delegates[MAX_WINS];

static void start_app(void)
{
    static bool started;
    if (started) return;
    started = true;
    [NSApplication sharedApplication];
    if (shot_path()) {                      /* for --input: views to give events to, nothing on the screen */
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        return;
    }
    NSApp.activationPolicy = NSApplicationActivationPolicyRegular;
    NSMenu *bar = [NSMenu new], *menu = [NSMenu new];
    NSMenuItem *top = [NSMenuItem new];
    [bar addItem:top];
    top.submenu = menu;
    [menu addItemWithTitle:@"Quit Preview" action:@selector(terminate:) keyEquivalent:@"q"];
    NSApp.mainMenu = bar;
    [NSApp finishLaunching];
    [NSApp activateIgnoringOtherApps:YES];
}

/* Take the Mac's events until `until`, or until one has been handled */
static void pump(NSDate *until)
{
    @autoreleasepool {
        NSEvent *e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:until inMode:NSDefaultRunLoopMode dequeue:YES];
        if (!e) return;
        /* Command+D is the preview's own: dark and light */
        if (e.type == NSEventTypeKeyDown && (e.modifierFlags & NSEventModifierFlagCommand)
            && [e.charactersIgnoringModifiers isEqualToString:@"d"]) { preview_toggle_dark(); return; }
        [NSApp sendEvent:e];
    }
}

bool win_available(void) { return true; }

int win_create_ex(const struct win_opts *o)
{
    int id = 1;
    while (id <= MAX_WINS && wins[id - 1].used) id++;
    if (!o || id > MAX_WINS) return -1;
    struct pwin *p = &wins[id - 1];
    *p = (struct pwin){ 0 };
    p->used = true;
    resize_buffer(p, o->w < 80 ? 80 : o->w, o->h < 40 ? 40 : o->h);
    if (shot_path() && !getenv("MEOAPP_PREVIEW_INPUT")) return id;
    @autoreleasepool {
        start_app();
        NSWindowStyleMask style = o->flags & WIN_F_FRAMELESS ? NSWindowStyleMaskBorderless
                                  : NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable;
        p->window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, p->w, p->h) styleMask:style
                                              backing:NSBackingStoreBuffered defer:NO];
        p->window.releasedWhenClosed = NO;
        p->window.title = o->title ? @(o->title) : @"";
        p->view = [[PreviewView alloc] initWithFrame:NSMakeRect(0, 0, p->w, p->h)];
        p->view.winId = id;
        p->view.wantsLayer = YES;
        p->view.layer.magnificationFilter = kCAFilterNearest;
        p->window.contentView = p->view;
        delegates[id - 1] = [PreviewDelegate new];
        delegates[id - 1].winId = id;
        p->window.delegate = delegates[id - 1];
        [p->window makeFirstResponder:p->view];
        if (!shot_path()) {
            [p->window center];
            [p->window makeKeyAndOrderFront:nil];
        }
    }
    return id;
}

int win_create(const char *title, int w, int h)
{
    struct win_opts o = { .size = sizeof(o), .title = title, .x = WIN_POS_AUTO, .y = WIN_POS_AUTO, .w = w, .h = h };
    return win_create_ex(&o);
}

void win_close(int id)
{
    struct pwin *p = find(id);
    if (!p) return;
    [p->window close];
    p->window = nil;
    p->view = nil;
    free(p->px);
    p->px = NULL;
    p->used = false;
}

int win_surface(int id, struct gfx_surface *out)
{
    struct pwin *p = find(id);
    if (!p) return -1;
    gfx_surface_init(out, p->px, p->w, p->h, p->w);
    return 0;
}

void win_present(int id)
{
    struct pwin *p = find(id);
    if (!p) return;
    p->presented = true;
    last_present = millis();
    if (!first_present) first_present = last_present;
    if (!p->view) return;
    CGImageRef image = picture(p);
    p->view.layer.contents = (__bridge NSObject *)image;
    CGImageRelease(image);
    [CATransaction flush];
}

void win_present_rect(int id, int x, int y, int w, int h) { win_present(id); }

int win_client_size(int id, int *w, int *h)
{
    struct pwin *p = find(id);
    if (!p) return -1;
    *w = p->w; *h = p->h;
    return 0;
}

/* One buffer only, and no answer when a frame reaches the screen: the toolkit then draws and presents as it
 * does on a system that refuses both. */
int win_buffer_add(int id, struct gfx_surface *back) { return WIN_BUF_NOMEM; }
int win_back(int id, struct gfx_surface *back) { return WIN_BUF_GONE; }
int win_flip(int id, int generation, int x, int y, int w, int h) { return -1; }
int win_buffer_drop(int id) { return WIN_BUF_GONE; }
int win_request_frame(int id, int x, int y, int w, int h) { return -1; }

/* The pointer stays the Mac's, and nothing is dragged between windows. */
int win_set_cursor(int id, int shape) { return 0; }
int win_drag_answer(int id, int op, int word) { return -1; }

int win_poll(int id, struct win_event *ev)
{
    if (!shot_path()) pump([NSDate distantPast]);
    struct pwin *p = find(id);
    if (!p) return -1;
    if (!p->count) return 0;
    *ev = p->ev[p->head];
    p->head = (p->head + 1) % QUEUE;
    p->count--;
    return 1;
}

/* The first of the listed windows that has an event, waiting for one; 0 when the time is over */
static int wait_for_any(const int *ids, int n, uint32_t timeout_ms)
{
    unsigned start = millis();
    for (;;) {
        for (int i = 0; i < n; i++) {
            struct pwin *p = find(ids[i]);
            if (!p || p->count) return ids[i];
        }
        if (shot_path()) {
            if (last_present && (millis() - last_present >= SETTLE_MS || millis() - first_present >= SETTLE_MAX_MS)) write_shot();
            usleep(10000);
        } else {
            pump([NSDate dateWithTimeIntervalSinceNow:0.01]);
        }
        if (timeout_ms != WIN_WAIT_FOREVER && millis() - start >= timeout_ms) return 0;
    }
}

int win_wait(int id, struct win_event *ev, uint32_t timeout_ms)
{
    if (!find(id)) return -1;
    if (timeout_ms && !wait_for_any(&id, 1, timeout_ms)) return 0;
    return win_poll(id, ev);
}

int win_wait_any(const int *ids, int n, uint32_t timeout_ms) { return wait_for_any(ids, n, timeout_ms); }

/* thumbnails and screen captures exist on MeoOS only: nothing here reads another window */
int win_set_no_capture(int id, bool on)
{
    (void)on;
    return find(id) ? 0 : -1;
}

/* there is no log out or shut down to hold back here */
int win_hold_close(int id, const char *text)
{
    (void)text;
    return find(id) ? 0 : -1;
}

void win_set_resizable(int id)
{
    struct pwin *p = find(id);
    if (!p) return;
    p->resizable = true;
    p->window.styleMask |= NSWindowStyleMaskResizable;
    p->window.contentMinSize = NSMakeSize(p->w < 240 ? p->w : 240, p->h < 160 ? p->h : 160);
}

int win_set_over(int id, int base)
{
    struct pwin *p = find(id), *b = find(base);
    if (!p || !b || p == b) return -1;
    [b->window addChildWindow:p->window ordered:NSWindowAbove];
    return 0;
}

void win_screen_size(int *w, int *h) { *w = 800; *h = 600; }
/* Tabs in the title bar: the preview does not draw the system's bar. The app's own tabs show in the top rows of
 * the window, under the Mac's title bar; the width told is ignored. Nothing is ever full screen. */
int win_set_tabs_width(int id, int width)
{
    (void)width;
    return find(id) ? 0 : -1;
}
bool win_is_fullscreen(int id) { return false; }
void win_text_input(int id, int mode) {}
/* the app's menus are not drawn here; the toolkit handles their shortcuts itself */
void win_set_menus(int id, const char *spec) {}
int win_take_open(char *out, int max) { return 0; }

/* the clipboard is the preview's own: the Mac's is not touched */
int win_clip_set(const char *text, int bytes)
{
    if (bytes < 0 || bytes > (int)sizeof(clip)) return -1;
    memcpy(clip, text, (size_t)bytes);
    clip_len = bytes;
    return 0;
}
int win_clip_set_secret(const char *text, int bytes, uint32_t ttl_ms) { return win_clip_set(text, bytes); }
int win_clip_get(char *out, int max)
{
    int n = clip_len < max ? clip_len : max;
    if (n < 0) return -1;
    memcpy(out, clip, (size_t)n);
    return n;
}
int win_clip_size(void) { return clip_len; }
int win_clip_has(void) { return clip_len > 0; }
