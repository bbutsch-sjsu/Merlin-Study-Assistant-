#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#import <ApplicationServices/ApplicationServices.h>
#import <dispatch/dispatch.h>
#include <string.h>
#include <sys/sysctl.h>

// Route Dock/menu Quit through the same Tao window-close event as the title bar.
void studyGuardMenuQuit(void) {
    Class cls = object_getClass(NSApp.delegate);
    SEL sel = @selector(applicationShouldTerminate:);
    if (!cls || class_getInstanceMethod(cls,sel)) return;
    struct objc_method_description method = protocol_getMethodDescription(@protocol(NSApplicationDelegate), sel, NO, YES);
    IMP handler = imp_implementationWithBlock(^NSApplicationTerminateReply(id delegate, NSApplication *application) {
        for (NSWindow *window in application.windows) {
            if (!window.canBecomeKeyWindow || ![window.delegate respondsToSelector:@selector(windowShouldClose:)]) continue;
            [window deminiaturize:nil];
            [window makeKeyAndOrderFront:nil];
            [window.delegate windowShouldClose:window];
            return NSTerminateCancel;
        }
        return NSTerminateNow;
    });
    if (!class_addMethod(cls,sel,handler,method.types)) imp_removeBlock(handler);
}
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
int studyAppIcon(const char *path, char *out, size_t size) {
    @autoreleasepool {
        NSString *file = @(path);
        if (![NSFileManager.defaultManager fileExistsAtPath:file]) return 0;
        NSImage *icon = [NSWorkspace.sharedWorkspace iconForFile:file];
        if (!icon) return 0;
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:32 pixelsHigh:32 bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
        NSGraphicsContext *ctx = [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
        if (!ctx) return 0;
        [NSGraphicsContext saveGraphicsState];
        [NSGraphicsContext setCurrentContext:ctx];
        [icon drawInRect:NSMakeRect(0,0,32,32) fromRect:NSZeroRect operation:NSCompositingOperationCopy fraction:1.0];
        [NSGraphicsContext restoreGraphicsState];
        NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        return copyString([png base64EncodedStringWithOptions:0],out,size);
    }
}
int studyInstalledBundleId(const char *path, char *out, size_t size) {
    @autoreleasepool { return copyString([NSBundle bundleWithPath:@(path)].bundleIdentifier,out,size); }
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
static NSString *appLocation(NSURL *url) {
    return url.URLByResolvingSymlinksInPath.URLByStandardizingPath.path;
}
int studyRunningAppLocation(int pid, char *out, size_t size) {
    @autoreleasepool {
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
        return copyString(appLocation(app.bundleURL), out, size);
    }
}
int studyPickApplication(char *out, size_t size) {
    // Called on the picker worker. AppKit presents a sheet on its main queue;
    // the study timer and its event loop continue to run while it is open.
    if ([NSThread isMainThread]) return -1;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    __block int result = 0;
    dispatch_async(dispatch_get_main_queue(), ^{
        NSOpenPanel *panel = [NSOpenPanel openPanel];
        panel.title = @"Choose an app to block";
        panel.allowedFileTypes = @[@"app"];
        panel.canChooseFiles = YES;
        panel.canChooseDirectories = NO;
        panel.treatsFilePackagesAsDirectories = NO;
        panel.allowsMultipleSelection = NO;
        void (^finish)(NSModalResponse) = ^(NSModalResponse response) {
            if (response == NSModalResponseOK) {
                NSURL *url = panel.URL;
                NSString *path = appLocation(url);
                NSURL *binary = [NSBundle bundleWithURL:url].executableURL;
                if (path && binary.path && [NSFileManager.defaultManager isExecutableFileAtPath:binary.path]
                    && ![path isEqualToString:appLocation(NSBundle.mainBundle.bundleURL)])
                    result = copyString(path, out, size) ? 1 : -1;
                else
                    result = -1;
            }
            dispatch_semaphore_signal(done);
        };
        NSWindow *window = NSApp.keyWindow ?: NSApp.mainWindow;
        if (window) [panel beginSheetModalForWindow:window completionHandler:finish];
        else [panel beginWithCompletionHandler:finish];
    });
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    return result;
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

int studyMinimizeOpen(const char *target, int exempt) {
    @autoreleasepool {
        if (!AXIsProcessTrusted()) return 0;
        BOOL ok = YES;
        NSString *valueTarget = @(target);
        BOOL matchPath = valueTarget.isAbsolutePath;
        NSArray<NSRunningApplication *> *instances = matchPath
            ? NSWorkspace.sharedWorkspace.runningApplications
            : [NSRunningApplication runningApplicationsWithBundleIdentifier:valueTarget];
        for (NSRunningApplication *instance in instances) {
            pid_t pid = instance.processIdentifier;
            if (pid <= 0 || pid == exempt || instance.terminated || instance.hidden) continue;
            if (matchPath && ![appLocation(instance.bundleURL) isEqualToString:valueTarget]) continue;
            AXUIElementRef app = AXUIElementCreateApplication(pid);
            AXUIElementSetMessagingTimeout(app, 0.25f);
            CFTypeRef value = NULL;
            AXError error = AXUIElementCopyAttributeValue(app, kAXWindowsAttribute, &value);
            CFRelease(app);
            if (error != kAXErrorSuccess || !value) {
                if (!instance.terminated && error != kAXErrorNoValue) ok = NO;
                if (value) CFRelease(value);
                continue;
            }
            CFArrayRef windows = (CFArrayRef)value;
            for (CFIndex i = 0; i < CFArrayGetCount(windows); i++) {
                AXUIElementRef window = (AXUIElementRef)CFArrayGetValueAtIndex(windows, i);
                AXUIElementSetMessagingTimeout(window, 0.25f);
                Boolean settable = false;
                if (AXUIElementIsAttributeSettable(window, kAXMinimizedAttribute, &settable) != kAXErrorSuccess || !settable)
                    continue;
                if (AXUIElementSetAttributeValue(window, kAXMinimizedAttribute, kCFBooleanTrue) != kAXErrorSuccess)
                    ok = NO;
            }
            CFRelease(value);
        }
        return ok;
    }
}
