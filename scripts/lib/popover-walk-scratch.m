#import <AppKit/AppKit.h>

typedef void (^Step)(void);

@interface Body : NSView
@property(copy) Step onFrame;
@property(copy) Step onLayout;
@property(copy) Step onDraw;
@end
@implementation Body
- (void)setFrameSize:(NSSize)size {
  [super setFrameSize:size];
  if (self.onFrame) self.onFrame();
}
- (void)layout {
  [super layout];
  if (self.onLayout) self.onLayout();
}
- (void)drawRect:(NSRect)rect {
  if (self.onDraw) self.onDraw();
}
@end

static NSWindow *Anchor(NSRect frame) {
  NSWindow *window = [[NSWindow alloc] initWithContentRect:frame styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
  window.releasedWhenClosed = NO;
  window.level = -1000000;
  window.alphaValue = 0;
  [window orderBack:nil];
  return window;
}

static NSPopover *Popover(Body *body) {
  NSPopover *popover = [NSPopover new];
  popover.behavior = NSPopoverBehaviorApplicationDefined;
  popover.animates = NO;
  if (@available(macOS 14.0, *)) popover.hasFullSizeContent = YES;
  NSViewController *controller = [NSViewController new];
  controller.view = body;
  controller.preferredContentSize = NSMakeSize(200, 120);
  popover.contentViewController = controller;
  return popover;
}

static void Turn(void) {
  [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.03]];
}

typedef void (^Scene)(NSWindow *window, NSPopover *popover, Body *body);

static int thrown = 0;

static void Walk(NSString *name, BOOL shown, Scene scene) {
  @autoreleasepool {
    NSRect screen = NSScreen.mainScreen.visibleFrame;
    NSWindow *window = Anchor(NSMakeRect(NSMidX(screen) - 300, NSMidY(screen) - 200, 600, 400));
    Body *body = [[Body alloc] initWithFrame:NSMakeRect(0, 0, 200, 120)];
    NSPopover *popover = Popover(body);
    if (shown) {
      [popover showRelativeToRect:NSMakeRect(280, 200, 20, 20) ofView:window.contentView preferredEdge:NSRectEdgeMinY];
      Turn();
    }
    NSString *result = popover.isShown == shown ? @"ok" : @"COULD NOT SET UP";
    @try {
      scene(window, popover, body);
      Turn();
    } @catch (NSException *problem) {
      thrown += 1;
      NSMutableArray *frames = [NSMutableArray new];
      for (NSString *line in problem.callStackSymbols) {
        if ([line containsString:@"Popover"] || [line containsString:@"setFrame"]) [frames addObject:[[line componentsSeparatedByString:@" "] lastObject] ?: line];
        if (frames.count < 1 && [line containsString:@"AppKit"]) continue;
      }
      result = [NSString stringWithFormat:@"THROWS %@: %@", problem.name, problem.reason];
      printf("%s\n", [NSString stringWithFormat:@"%@\n    -> %@", name, result].UTF8String);
      for (NSString *line in [problem.callStackSymbols subarrayWithRange:NSMakeRange(0, MIN(12, problem.callStackSymbols.count))]) printf("       %s\n", line.UTF8String);
      result = nil;
    }
    if (result) printf("%s\n    -> %s, still shown: %s\n", name.UTF8String, result.UTF8String, popover.isShown ? "yes" : "no");
    body.onFrame = nil;
    body.onLayout = nil;
    body.onDraw = nil;
    @try {
      [popover close];
      [window close];
      Turn();
    } @catch (NSException *problem) {
      printf("    (cleanup threw: %s)\n", problem.reason.UTF8String);
    }
  }
}

int main(void) {
  @autoreleasepool {
    [NSApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
    printf("macOS %s, %lu screens\n", NSProcessInfo.processInfo.operatingSystemVersionString.UTF8String, (unsigned long)NSScreen.screens.count);
    NSRect moved = NSMakeRect(120, 80, 20, 20);

    Walk(@"move the anchor", YES, ^(NSWindow *w, NSPopover *p, Body *b) { p.positioningRect = moved; });
    Walk(@"anchor outside the view", YES, ^(NSWindow *w, NSPopover *p, Body *b) { p.positioningRect = NSMakeRect(5000, 5000, 20, 20); });
    Walk(@"anchor left and below the view", YES, ^(NSWindow *w, NSPopover *p, Body *b) { p.positioningRect = NSMakeRect(-5000, -5000, 20, 20); });
    Walk(@"empty anchor", YES, ^(NSWindow *w, NSPopover *p, Body *b) { p.positioningRect = NSZeroRect; });
    Walk(@"anchor window on no screen", YES, ^(NSWindow *w, NSPopover *p, Body *b) { [w setFrameOrigin:NSMakePoint(90000, 90000)]; p.positioningRect = moved; });
    Walk(@"show with the window on no screen", NO, ^(NSWindow *w, NSPopover *p, Body *b) { [w setFrameOrigin:NSMakePoint(90000, 90000)]; [p showRelativeToRect:moved ofView:w.contentView preferredEdge:NSRectEdgeMinY]; });
    Walk(@"show with the anchor outside the view", NO, ^(NSWindow *w, NSPopover *p, Body *b) { [p showRelativeToRect:NSMakeRect(5000, 5000, 20, 20) ofView:w.contentView preferredEdge:NSRectEdgeMinY]; });
    Walk(@"anchor window ordered out", YES, ^(NSWindow *w, NSPopover *p, Body *b) { [w orderOut:nil]; p.positioningRect = moved; });
    Walk(@"anchor window closed", YES, ^(NSWindow *w, NSPopover *p, Body *b) { [w close]; p.positioningRect = moved; });
    Walk(@"anchor view removed", YES, ^(NSWindow *w, NSPopover *p, Body *b) { w.contentView = [NSView new]; p.positioningRect = moved; });
    Walk(@"anchor view shrunk to nothing", YES, ^(NSWindow *w, NSPopover *p, Body *b) { [w setContentSize:NSMakeSize(1, 1)]; p.positioningRect = moved; });
    Walk(@"closed, then moved", YES, ^(NSWindow *w, NSPopover *p, Body *b) { [p close]; p.positioningRect = moved; });
    Walk(@"never shown, then moved", NO, ^(NSWindow *w, NSPopover *p, Body *b) { p.positioningRect = moved; });
    Walk(@"content size change", YES, ^(NSWindow *w, NSPopover *p, Body *b) { p.contentSize = NSMakeSize(300, 260); });
    Walk(@"closed, then content size change", YES, ^(NSWindow *w, NSPopover *p, Body *b) { [p close]; p.contentSize = NSMakeSize(300, 260); });

    for (NSString *when in @[@"window did move", @"window did resize", @"content resized", @"content laid out", @"content drawn"]) {
      void (^arm)(NSPopover *, Body *) = ^(NSPopover *p, Body *b) {
        __block BOOL done = NO;
        __weak NSPopover *weak = p;
        Step close = ^{
          if (done) return;
          done = YES;
          [weak close];
        };
        NSWindow *own = b.window;
        if ([when hasPrefix:@"window did"]) {
          NSString *note = [when hasSuffix:@"move"] ? NSWindowDidMoveNotification : NSWindowDidResizeNotification;
          [NSNotificationCenter.defaultCenter addObserverForName:note object:own queue:nil usingBlock:^(NSNotification *n) { close(); }];
        } else if ([when hasSuffix:@"resized"]) {
          b.onFrame = close;
        } else if ([when hasSuffix:@"out"]) {
          b.onLayout = close;
          b.needsLayout = YES;
        } else {
          b.onDraw = close;
          b.needsDisplay = YES;
        }
      };
      Walk([NSString stringWithFormat:@"closed while moving the anchor (%@)", when], YES, ^(NSWindow *w, NSPopover *p, Body *b) { arm(p, b); p.positioningRect = moved; });
      Walk([NSString stringWithFormat:@"closed during a content size change (%@)", when], YES, ^(NSWindow *w, NSPopover *p, Body *b) { arm(p, b); p.contentSize = NSMakeSize(300, 260); });
      Walk([NSString stringWithFormat:@"closed while AppKit follows the anchor view (%@)", when], YES, ^(NSWindow *w, NSPopover *p, Body *b) { arm(p, b); [w setContentSize:NSMakeSize(500, 300)]; });
    }
    Walk(@"closed on the next turn instead", YES, ^(NSWindow *w, NSPopover *p, Body *b) {
      __block BOOL done = NO;
      [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidMoveNotification object:b.window queue:nil usingBlock:^(NSNotification *n) {
        if (done) return;
        done = YES;
        dispatch_async(dispatch_get_main_queue(), ^{ [p close]; });
      }];
      p.positioningRect = moved;
    });
    printf("%d states throw\n", thrown);
  }
  return 0;
}
