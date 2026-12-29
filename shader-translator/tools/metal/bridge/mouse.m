// Entry: the mouse look, through AppKit. A click inside the game's window hides the cursor and
// frees it from the pointer, so that motion has no screen edge; F6 (F8 with WINMAC_KEYMAP=xbox),
// Option+Esc or the window losing the focus give it back. Plain Esc goes to the title.
// WINMAC_MOUSE_PAD=0 turns it off.
//
// With WINMAC_TRACKPAD_PRESSURE=1 also how hard a Force Touch trackpad is clicked.
#import <AppKit/AppKit.h>
#include <os/lock.h>
#include "entries.h"

enum { LEFT = 1, RIGHT = 2, MIDDLE = 4, BACK = 8, FORWARD = 16, TRIGGERS = LEFT | RIGHT };

// The click held: its last pressure (0 to 1) and stage, whether a pressure event came since its
// mouse down, and whether that came from a device that sends them.
struct click { double pressure; int stage; bool seen, capable; };

// What was heard since the last poll. The main thread writes it, any thread polls.
static os_unfair_lock lock = OS_UNFAIR_LOCK_INIT;
static struct { double dx, dy, scroll; uint32_t held, pressed; struct click click; bool captured, heard; } input;

// The main thread's.
static bool captured, wants_pressure;
static __weak NSWindow *window;

static bool is_off(const char *name)
{
    const char *value = getenv(name);
    return value && (!strcmp(value, "0") || !strcmp(value, "off") || !strcmp(value, "false"));
}

static void capture(bool on)
{
    if (on == captured) return;
    captured = on;
    CGAssociateMouseAndMouseCursorPosition(!on);
    if (on) [NSCursor hide];
    else [NSCursor unhide];
    os_unfair_lock_lock(&lock);
    memset(&input, 0, sizeof input);
    input.heard = true;
    input.captured = on;
    os_unfair_lock_unlock(&lock);
}

static uint32_t button_of(NSEvent *event)
{
    switch (event.type) {
        case NSEventTypeLeftMouseDown: case NSEventTypeLeftMouseUp: return LEFT;
        case NSEventTypeRightMouseDown: case NSEventTypeRightMouseUp: return RIGHT;
        default: return event.buttonNumber == 3 ? BACK : event.buttonNumber == 4 ? FORWARD : MIDDLE;
    }
}

static NSPressureConfiguration *whole_range(void)
{
    static NSPressureConfiguration *configuration;
    if (!configuration)
        configuration = [[NSPressureConfiguration alloc] initWithPressureBehavior:NSPressureBehaviorPrimaryGeneric];
    return configuration;
}

static void set_pressure_of(NSView *view)
{
    view.pressureConfiguration = whole_range();
    for (NSView *inner in view.subviews) set_pressure_of(inner);
}

static void button_down(NSEvent *event)
{
    if (!captured) {
        // Only a click into the picture of the window in front captures: its title bar stays the window's.
        NSWindow *clicked = event.window;
        NSView *content = clicked.contentView;
        if (event.type != NSEventTypeLeftMouseDown || !content || !clicked.isKeyWindow || !NSApp.isActive) return;
        if (!NSPointInRect([content convertPoint:event.locationInWindow fromView:nil], content.bounds)) return;
        window = clicked;
        if (wants_pressure) set_pressure_of(content);
        capture(true);
        return;
    }
    uint32_t button = button_of(event);
    if (wants_pressure && (button & TRIGGERS)) [whole_range() set];
    os_unfair_lock_lock(&lock);
    if ((button & TRIGGERS) && !(input.held & TRIGGERS))
        input.click = (struct click){.capable = wants_pressure && (event.associatedEventsMask & NSEventMaskPressure)};
    input.held |= button;
    input.pressed |= button;
    os_unfair_lock_unlock(&lock);
}

static void button_up(NSEvent *event)
{
    os_unfair_lock_lock(&lock);
    input.held &= ~button_of(event);
    if (!(input.held & TRIGGERS)) input.click = (struct click){0};
    os_unfair_lock_unlock(&lock);
}

static void key_down(NSEvent *event)
{
    enum { ESCAPE = 53, F6 = 97, F8 = 100 };
    const char *layout = getenv("WINMAC_KEYMAP");
    unsigned short toggles = layout && !strcasecmp(layout, "xbox") ? F8 : F6;
    if (event.keyCode == ESCAPE && (event.modifierFlags & NSEventModifierFlagOption)) {
        capture(false);
    } else if (event.keyCode == toggles) {
        window = event.window;
        capture(!captured && window.isKeyWindow && NSApp.isActive);
    }
}

static void moved(NSEvent *event)
{
    if (!captured) return;
    double dx = 0, dy = 0, scroll = 0;
    if (event.type != NSEventTypeScrollWheel) {
        dx = event.deltaX;
        dy = event.deltaY;
    } else if (event.momentumPhase == NSEventPhaseNone) {
        scroll = event.scrollingDeltaY;
    }
    if (!isfinite(dx) || !isfinite(dy) || !isfinite(scroll)) return;
    os_unfair_lock_lock(&lock);
    input.dx += dx;
    input.dy += dy;
    input.scroll += scroll;
    os_unfair_lock_unlock(&lock);
}

static void pressed_harder(NSEvent *event)
{
    double pressure = event.pressure;
    os_unfair_lock_lock(&lock);
    if (input.captured && (input.held & TRIGGERS) && isfinite(pressure)) {
        input.click.pressure = fmin(fmax(pressure, 0), 1);
        input.click.stage = (int)event.stage;
        input.click.seen = true;
    }
    os_unfair_lock_unlock(&lock);
}

static void hear(NSEvent *event)
{
    switch (event.type) {
        case NSEventTypeKeyDown: return key_down(event);
        case NSEventTypePressure: return pressed_harder(event);
        case NSEventTypeLeftMouseDown: case NSEventTypeRightMouseDown: case NSEventTypeOtherMouseDown: return button_down(event);
        case NSEventTypeLeftMouseUp: case NSEventTypeRightMouseUp: case NSEventTypeOtherMouseUp: return button_up(event);
        default: return moved(event);
    }
}

// On the main thread, once.
static void listen_to_the_window(void)
{
    const char *pressure = getenv("WINMAC_TRACKPAD_PRESSURE");
    wants_pressure = pressure && *pressure && !is_off("WINMAC_TRACKPAD_PRESSURE");
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserverForName:NSApplicationDidResignActiveNotification object:nil queue:NSOperationQueue.mainQueue
                    usingBlock:^(NSNotification *note) { (void)note; capture(false); }];
    [center addObserverForName:NSWindowDidResignKeyNotification object:nil queue:NSOperationQueue.mainQueue
                    usingBlock:^(NSNotification *note) { if (note.object == window) capture(false); }];
    NSEventMask mask = NSEventMaskMouseMoved | NSEventMaskLeftMouseDragged | NSEventMaskRightMouseDragged
        | NSEventMaskOtherMouseDragged | NSEventMaskLeftMouseDown | NSEventMaskLeftMouseUp | NSEventMaskRightMouseDown
        | NSEventMaskRightMouseUp | NSEventMaskOtherMouseDown | NSEventMaskOtherMouseUp | NSEventMaskScrollWheel
        | NSEventMaskKeyDown | (wants_pressure ? NSEventMaskPressure : 0);
    [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *event) {
        hear(event);
        return event;
    }];
    os_unfair_lock_lock(&lock);
    input.heard = true;
    os_unfair_lock_unlock(&lock);
}

// Motion and scroll since the last call, the buttons held or pressed since, and the click held.
// `ok` 0 until the window's events are heard.
uint32_t poll_mouse(void *p)
{
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        if (!is_off("WINMAC_MOUSE_PAD")) dispatch_async(dispatch_get_main_queue(), ^{ listen_to_the_window(); });
    });
    struct poll_mouse_args *a = p;
    os_unfair_lock_lock(&lock);
    *a = (struct poll_mouse_args){
        .dx = input.dx, .dy = input.dy, .scroll_y = input.scroll, .pressure = input.click.pressure,
        .buttons = input.held | input.pressed, .captured = input.captured, .stage = (u64)input.click.stage,
        .pressure_seen = input.click.seen, .pressure_capable = input.click.capable, .ok = input.heard,
    };
    input.dx = input.dy = input.scroll = 0;
    input.pressed = 0;
    os_unfair_lock_unlock(&lock);
    return 0;
}
