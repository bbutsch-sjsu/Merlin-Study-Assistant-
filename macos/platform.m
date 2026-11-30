#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#include <string.h>
#include <sys/sysctl.h>

static int copyString(NSString *value, char *out, size_t size) {
    const char *s = value.UTF8String;
    return s && strlcpy(out, s, size) < size;
}
int studyAppPath(const char *bundle, char *out, size_t size) {
    @autoreleasepool {
        NSURL *url = [NSWorkspace.sharedWorkspace URLForApplicationWithBundleIdentifier:@(bundle)];
        return url && copyString([NSBundle bundleWithURL:url].executablePath,out,size);
    }
}
int studyDefault(char *out, size_t size) {
    @autoreleasepool {
        NSURL *url = [NSWorkspace.sharedWorkspace URLForApplicationToOpenURL:[NSURL URLWithString:@"https://example.org"]];
        return url && copyString([NSBundle bundleWithURL:url].bundleIdentifier,out,size);
    }
}
int studyIdentity(int pid, char *out, size_t size) {
    @autoreleasepool { return copyString([NSRunningApplication runningApplicationWithProcessIdentifier:pid].bundleIdentifier,out,size); }
}
static BOOL hasArgument(pid_t pid, const char *expected, char *buffer, size_t capacity) {
    int mib[] = {CTL_KERN, KERN_PROCARGS2, pid};
    size_t size = capacity;
    int argc;
    if (sysctl(mib, 3, buffer, &size, NULL, 0) != 0 || size < sizeof(argc)) return NO;
    memcpy(&argc, buffer, sizeof(argc));

    // Skip the saved executable path and padding before argv. Read only argc strings.
    const char *end = buffer + size;
    const char *arg = memchr(buffer + sizeof(argc), '\0', size - sizeof(argc));
    if (!arg) return NO;
    while (arg < end && *arg == '\0') arg++;
    for (int i = 0; i < argc && arg < end; i++) {
        const char *next = memchr(arg, '\0', end - arg);
        if (!next) break;
        if (i != 0 && strcmp(arg, expected) == 0) return YES;
        arg = next + 1;
    }
    return NO;
}
int studyProfilePid(const char *bundle, const char *profileArgument) {
    @autoreleasepool {
        NSArray<NSRunningApplication *> *apps =
            [NSRunningApplication runningApplicationsWithBundleIdentifier:@(bundle)];
        if (apps.count == 0) return 0;
        int capacity;
        size_t size = sizeof(capacity);
        int mib[] = {CTL_KERN, KERN_ARGMAX};
        if (sysctl(mib, 2, &capacity, &size, NULL, 0) != 0 || capacity <= 0) return 0;
        char *buffer = malloc((size_t)capacity);
        if (!buffer) return 0;
        pid_t match = 0;
        for (NSRunningApplication *app in apps) {
            pid_t pid = app.processIdentifier;
            if (pid > 0 && hasArgument(pid, profileArgument, buffer, (size_t)capacity)) {
                match = pid;
                break;
            }
        }
        free(buffer);
        return match;
    }
}
int studyFront(void) { @autoreleasepool { return NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier; } }
int studyAccessibilityAllowed(void) { return AXIsProcessTrusted(); }
int studyOpenAccessibilitySettings(void) {
    @autoreleasepool {
        NSURL *url = [NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"];
        return [NSWorkspace.sharedWorkspace openURL:url];
    }
}
static BOOL restoreBrowserWindow(pid_t pid) {
    if (!AXIsProcessTrusted()) return YES;
    AXUIElementRef app = AXUIElementCreateApplication(pid);
    CFTypeRef value = NULL;
    AXError result = AXUIElementCopyAttributeValue(app, kAXWindowsAttribute, &value);
    CFRelease(app);
    if (result != kAXErrorSuccess || !value) return YES;

    CFArrayRef windows = (CFArrayRef)value;
    AXUIElementRef minimizedWindow = NULL;
    BOOL hasWindow = CFArrayGetCount(windows) > 0;
    for (CFIndex index = 0; index < CFArrayGetCount(windows); index++) {
        AXUIElementRef window = (AXUIElementRef)CFArrayGetValueAtIndex(windows, index);
        CFTypeRef minimized = NULL;
        AXUIElementCopyAttributeValue(window, kAXMinimizedAttribute, &minimized);
        BOOL isMinimized = minimized == kCFBooleanTrue;
        if (minimized) CFRelease(minimized);
        if (!isMinimized) {
            minimizedWindow = NULL;
            break;
        }
        if (!minimizedWindow) minimizedWindow = window;
    }
    if (minimizedWindow) {
        hasWindow = AXUIElementSetAttributeValue(minimizedWindow, kAXMinimizedAttribute,
                                                 kCFBooleanFalse) == kAXErrorSuccess;
    }
    CFRelease(windows);
    return hasWindow;
}
int studyActivate(int pid) {
    @autoreleasepool {
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
        if (!app || !restoreBrowserWindow(pid)) return 0;
        if (app.hidden) [app unhide];
        if (@available(macOS 14.0, *)) {
            [NSApp yieldActivationToApplication:app];
            return [app activateFromApplication:NSRunningApplication.currentApplication options:0];
        }
        return [app activateWithOptions:NSApplicationActivateIgnoringOtherApps];
    }
}
int studyMinimize(int pid) {
    @autoreleasepool {
        if (studyFront()!=pid) return 1;
        if (!AXIsProcessTrusted()) return 0;
        AXUIElementRef app=AXUIElementCreateApplication(pid);
        CFTypeRef window=NULL;
        AXError result=AXUIElementCopyAttributeValue(app,kAXFocusedWindowAttribute,&window);
        if (result==kAXErrorSuccess && window && studyFront()==pid)
            result=AXUIElementSetAttributeValue((AXUIElementRef)window,kAXMinimizedAttribute,kCFBooleanTrue);
        if(window) CFRelease(window);
        CFRelease(app);
        return result==kAXErrorSuccess || result==kAXErrorNoValue;
    }
}
