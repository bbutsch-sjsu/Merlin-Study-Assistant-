#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#include <string.h>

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
int studyFront(void) { @autoreleasepool { return NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier; } }
int studyActivate(int pid) {
    @autoreleasepool { return [[NSRunningApplication runningApplicationWithProcessIdentifier:pid] activateWithOptions:NSApplicationActivateIgnoringOtherApps]; }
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
