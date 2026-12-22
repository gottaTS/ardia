#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <IOKit/ps/IOPowerSources.h>
#import <ServiceManagement/ServiceManagement.h>

#include <dlfcn.h>
#include <mach-o/dyld.h>
#include <pthread.h>

#include <algorithm>
#include <functional>
#include <map>
#include <string>
#include <vector>

extern "C" {
#include "recorder.h"
}

namespace {

using Mark = uint64_t (*)();
using Table = const tripwire_table *(*)();

Mark gMark;
Table gTable;

bool Plumbing(const std::string &path) {
  return path.find("libtripwire") != std::string::npos || path.find("/libsystem_") != std::string::npos;
}

std::string ModulePath(const tripwire_table *table, uint64_t packed) {
  const uint64_t module = packed >> 48;
  return module == 0xffff ? "?" : table->modules[module].path;
}

std::string Service(const tripwire_entry &entry, const tripwire_table *table) {
  if (std::string(entry.target) == "message:receive") return "idle";
  for (uint32_t index = 0; index < entry.frame_count; index++) {
    const std::string path = ModulePath(table, entry.frames[index]);
    if (!Plumbing(path)) return path.substr(path.rfind('/') + 1) + (entry.kind == TRIPWIRE_MESSAGE ? "" : "(" + std::string(entry.call) + ")");
  }
  return "unnamed";
}

std::string Stack(const tripwire_entry &entry, const tripwire_table *table) {
  std::string named;
  int shown = 0;
  for (uint32_t index = 0; index < entry.frame_count && shown < 7; index++) {
    const uint64_t packed = entry.frames[index];
    const std::string path = ModulePath(table, packed);
    if (path == "?" || Plumbing(path)) continue;
    Dl_info info;
    const void *address = (const void *)((packed & 0xffffffffffffull) + table->modules[packed >> 48].bias - 1);
    if (!dladdr(address, &info) || !info.dli_sname) continue;
    named += (shown++ ? " < " : "") + std::string(info.dli_sname);
  }
  return named;
}

uint64_t Report(const std::string &scene, uint64_t from, int stacks) {
  const tripwire_table *table = gTable();
  const uint64_t to = gMark();
  std::map<std::string, uint64_t> by_target;
  std::map<uint32_t, uint64_t> by_entry;
  for (uint64_t at = from; at < to; at++) {
    const uint32_t slot = table->journal[at % TRIPWIRE_MAX_JOURNAL].entry;
    by_target[Service(table->entries[slot], table)]++;
    by_entry[slot]++;
  }
  printf("SCENE %s total=%llu", scene.c_str(), to - from);
  for (const auto &[target, count] : by_target) printf(" %s=%llu", target.c_str(), count);
  printf("\n");
  std::vector<std::pair<uint32_t, uint64_t>> order(by_entry.begin(), by_entry.end());
  std::sort(order.begin(), order.end(), [](auto &a, auto &b) { return a.second > b.second; });
  for (int index = 0; index < stacks && index < (int)order.size(); index++)
    printf("    x%llu %s\n", order[index].second, Stack(table->entries[order[index].first], table).c_str());
  fflush(stdout);
  return to - from;
}

uint64_t Count(const std::string &scene, int stacks, const std::function<void()> &work) {
  const uint64_t from = gMark();
  @autoreleasepool {
    work();
  }
  return Report(scene, from, stacks);
}

void Turn(double seconds) {
  NSDate *until = [NSDate dateWithTimeIntervalSinceNow:seconds];
  while (NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:until inMode:NSDefaultRunLoopMode dequeue:YES])
    [NSApp sendEvent:event];
}

NSMutableArray<NSWindow *> *Windows(int count) {
  NSMutableArray<NSWindow *> *windows = [NSMutableArray array];
  for (int index = 0; index < count; index++) {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(40 + index * 12, 40 + index * 8, 640, 420)
                                                   styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskResizable
                                                     backing:NSBackingStoreBuffered
                                                       defer:NO];
    window.releasedWhenClosed = NO;
    [window orderFront:nil];
    [windows addObject:window];
  }
  return windows;
}

void OcclusionPass() {
  NSArray<NSWindow *> *windows = [NSApp.orderedWindows copy];
  for (NSWindow *window in windows) {
    if (!window.isVisible || !(window.occlusionState & NSWindowOcclusionStateVisible)) continue;
    for (NSWindow *above in windows) {
      if (above == window) break;
      if (above.isVisible && NSContainsRect(above.frame, window.frame)) break;
    }
  }
}

void BuildDisplay(NSScreen *screen) {
  const CGDirectDisplayID display = [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
  (void)screen.frame;
  (void)screen.visibleFrame;
  (void)screen.backingScaleFactor;
  (void)screen.maximumPotentialExtendedDynamicRangeColorComponentValue;
  (void)screen.maximumExtendedDynamicRangeColorComponentValue;
  if (CGColorSpaceRef space = screen.colorSpace.CGColorSpace)
    if (CFDataRef profile = CGColorSpaceCopyICCData(space)) CFRelease(profile);
  (void)CGDisplayUsesForceToGray();
  (void)screen.minimumRefreshInterval;
  (void)CGDisplayRotation(display);
  (void)CGDisplayIsBuiltin(display);
  (void)screen.localizedName;
}

bool ChangeDisplay() {
  const CGDirectDisplayID display = CGMainDisplayID();
  CGDisplayModeRef now = CGDisplayCopyDisplayMode(display);
  NSArray *modes = CFBridgingRelease(CGDisplayCopyAllDisplayModes(display, nullptr));
  bool changed = false;
  for (id candidate in modes) {
    CGDisplayModeRef mode = (__bridge CGDisplayModeRef)candidate;
    if (!CGDisplayModeIsUsableForDesktopGUI(mode)) continue;
    if (CGDisplayModeGetWidth(mode) == CGDisplayModeGetWidth(now) && CGDisplayModeGetHeight(mode) == CGDisplayModeGetHeight(now)) continue;
    changed = CGDisplaySetDisplayMode(display, mode, nullptr) == kCGErrorSuccess;
    if (changed) break;
  }
  CGDisplayModeRelease(now);
  return changed;
}

}

int main() {
  gMark = (Mark)dlsym(RTLD_DEFAULT, "ardia_tripwire_mark");
  gTable = (Table)dlsym(RTLD_DEFAULT, "ardia_tripwire_table");
  if (!gMark || !gTable || !gTable()) {
    fprintf(stderr, "macos-scenes: the recorder isn't loaded\n");
    return 65;
  }
  @autoreleasepool {
    [NSApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    [NSApp finishLaunching];
    Turn(1);

    Count("run loop, nothing to do", 3, [&] { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, false); });

    const uint64_t before_worker = gMark();
    pthread_t worker;
    pthread_create(&worker, nullptr, [](void *) -> void * {
      if (CFTypeRef info = IOPSCopyPowerSourcesInfo()) CFRelease(info);
      return nullptr;
    }, nullptr);
    pthread_join(worker, nullptr);
    const uint64_t worker_power = gMark() - before_worker;
    printf("CHECK worker calls recorded on the main thread=%llu\n", worker_power);

    Count("battery read x10", 2, [&] {
      for (int index = 0; index < 10; index++)
        if (CFTypeRef info = IOPSCopyPowerSourcesInfo()) CFRelease(info);
    });

    [NSCursor.IBeamCursor set];
    int differs = 0;
    Count("mouse move cursor check x100", 3, [&] {
      for (int index = 0; index < 100; index++)
        if (NSCursor.currentSystemCursor != NSCursor.IBeamCursor) differs++;
    });
    printf("CHECK cursor compared as different %d of 100\n", differs);
    Count("mouse move cursor check and set x100", 3, [&] {
      for (int index = 0; index < 100; index++)
        if (NSCursor.currentSystemCursor != NSCursor.IBeamCursor) [NSCursor.IBeamCursor set];
    });

    Count("open at login, state x1", 2, [&] { (void)SMAppService.mainAppService.status; });
    Count("open at login, state x1 again", 2, [&] { (void)SMAppService.mainAppService.status; });
    Count("spelling service, first use", 4, [&] { (void)NSSpellChecker.sharedSpellChecker; });

    NSOpenPanel *first = nil;
    NSOpenPanel *kept = nil;
    Count("open panel, first made", 8, [&] { kept = [NSOpenPanel openPanel]; });
    first = kept;
    Count("open panel, second made", 8, [&] { kept = [NSOpenPanel openPanel]; });
    printf("CHECK second panel is the first one=%d\n", first == kept);
    first = nil;
    kept = nil;
    Turn(0.5);
    Count("open panel, made after release", 8, [&] { kept = [NSOpenPanel openPanel]; });
    kept = nil;

    for (int count : {1, 5, 20}) {
      const std::string label = std::to_string(count) + " windows";
      NSMutableArray<NSWindow *> *windows = Windows(count);
      Turn(1);
      Count("occlusion pass, " + label, 3, [&] { OcclusionPass(); });
      Count("ask each window for its screen, " + label, 3, [&] {
        for (NSWindow *window in windows) (void)window.screen;
      });
      Count("rebuild one display, " + label, 6, [&] { BuildDisplay(NSScreen.screens.firstObject); });
      Count("rebuild a display for each window, " + label, 3, [&] {
        for (NSUInteger index = 0; index < windows.count; index++) BuildDisplay(NSScreen.screens.firstObject);
      });
      int callbacks = 0;
      CGDisplayRegisterReconfigurationCallback(
          [](CGDirectDisplayID, CGDisplayChangeSummaryFlags, void *seen) { ++*static_cast<int *>(seen); }, &callbacks);
      bool changed = false;
      Count("display change, " + label, 12, [&] {
        changed = ChangeDisplay();
        Turn(3);
      });
      printf("CHECK display changed=%d callbacks=%d\n", changed, callbacks);
      for (NSWindow *window in windows) [window close];
      Turn(0.5);
    }
  }
  printf("CHECK images loaded=%u modules recorded=%u of %d dropped=%llu\n", _dyld_image_count(), gTable()->module_count, TRIPWIRE_MAX_MODULES, gTable()->dropped);
  fflush(stdout);
  _exit(0);
}
