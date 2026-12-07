#import <AppKit/AppKit.h>

#include <cstdio>

#include "ardia/core/ac_invisible_window.h"

namespace {

int g_failures = 0;

void Expect(bool ok, const char* scenario) {
  if (!ok) {
    std::fprintf(stderr, "FAIL %s\n", scenario);
    ++g_failures;
  }
}

int AlphaObservers(NSWindow* window) {
  id info = (__bridge id)window.observationInfo;
  if (!info) {
    return 0;
  }
  NSString* described = [info description];
  return static_cast<int>([described componentsSeparatedByString:@"Key path: alphaValue,"].count) - 1;
}

NSWindow* OffscreenWindow() {
  NSWindow* window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 64, 64)
                                                 styleMask:NSWindowStyleMaskBorderless
                                                   backing:NSBackingStoreBuffered
                                                     defer:YES];
  window.releasedWhenClosed = NO;
  return window;
}

void Drain() {
  for (int turn = 0; turn < 3; ++turn) {
    [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
  }
}

}

int main() {
  @autoreleasepool {
    [NSApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
  }

  __weak NSWindow* closed = nil;
  @autoreleasepool {
    NSWindow* window = OffscreenWindow();
    ardiacore::MakeInvisible(window);
    Expect(window.alphaValue == 0, "a pinned window starts transparent");
    Expect(window.ignoresMouseEvents, "a pinned window ignores mouse events");
    window.alphaValue = 1;
    Expect(window.alphaValue == 0, "the pin forces alpha back to 0 while the window is open");
    ardiacore::MakeInvisible(window);
    Expect(AlphaObservers(window) == 1, "pinning twice registers one alphaValue observer");

    [window close];
    Expect(AlphaObservers(window) == 0, "closing the window unregisters the alphaValue observer");
    window.alphaValue = 1;
    Expect(window.alphaValue == 1, "a closed window is no longer pinned");

    ardiacore::MakeInvisible(window);
    Expect(AlphaObservers(window) == 1, "pinning a closed window again registers one observer");
    window.alphaValue = 1;
    Expect(window.alphaValue == 0, "the new pin forces alpha back to 0");
    [window orderBack:nil];
    [window close];
    [window close];
    Expect(AlphaObservers(window) == 0, "closing the reopened window, twice, leaves no alphaValue observer");
    closed = window;
  }
  Drain();
  Expect(closed == nil, "the closed window deallocates");

  __weak NSWindow* dropped = nil;
  @autoreleasepool {
    NSWindow* window = OffscreenWindow();
    ardiacore::MakeInvisible(window);
    Expect(AlphaObservers(window) == 1, "a second window gets its own observer");
    dropped = window;
  }
  Drain();
  Expect(dropped == nil, "a pinned window released without closing deallocates");

  if (g_failures) {
    return 1;
  }
  std::printf("invisible window pin scenarios passed\n");
  return 0;
}
