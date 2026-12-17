// AppKit owns the panel and pumps its events on the window thread. Keep the
// selected path until the next UI tick; no callbacks into the Blood runtime.
#import <AppKit/AppKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <QuartzCore/QuartzCore.h>

@interface StudioFileFilter : NSObject <NSOpenSavePanelDelegate>
@end

@implementation StudioFileFilter
- (BOOL)panel:(id)sender shouldEnableURL:(NSURL *)url {
    return url.hasDirectoryPath || [url.lastPathComponent isEqualToString:@"project.json"]
        || [url.pathExtension.lowercaseString isEqualToString:@"blend"];
}
@end

static NSOpenPanel *picker;
static StudioFileFilter *filter;
static NSData *selection;
static BOOL showing, prepared;

void baku_panel_prepare(void) {
    if (prepared || showing || !NSThread.isMainThread) return;
    @autoreleasepool {
        if (!picker) picker = NSOpenPanel.openPanel;
        if (!filter) filter = [StudioFileFilter new];
        picker.delegate = filter;
        picker.canChooseDirectories = NO;
        picker.canChooseFiles = YES;
        picker.allowsMultipleSelection = NO;
        picker.animationBehavior = NSWindowAnimationBehaviorNone;
        UTType *blend = [UTType typeWithFilenameExtension:@"blend" conformingToType:UTTypeData];
        picker.allowedContentTypes = @[blend, UTTypeJSON];
        // Establish the remote AppKit view service before the first click.
        // Keep this presentation hidden until the user requests it.
        NSWindow *previous = NSApp.keyWindow;
        picker.alphaValue = 0;
        prepared = YES;
        [picker beginWithCompletionHandler:^(NSModalResponse result) {
            if (result == NSModalResponseOK) {
                selection = [picker.URL.path dataUsingEncoding:NSUTF8StringEncoding];
            }
            [picker.parentWindow removeChildWindow:picker];
            prepared = showing = NO;
        }];
        // Prime the WindowServer child relationship at zero opacity too.
        if (!previous) {
            for (NSWindow *window in NSApp.windows) {
                if (window != picker && window.isVisible && window.canBecomeMainWindow) {
                    previous = window;
                    break;
                }
            }
        }
        if (previous && previous != picker) {
            [previous addChildWindow:picker ordered:NSWindowAbove];
            [previous removeChildWindow:picker];
        }
        [picker orderOut:nil];
        [previous makeKeyWindow];
    }
}

uint32_t baku_panel_show(void) {
    if (!NSThread.isMainThread || showing) return 0;
    @autoreleasepool {
        NSWindow *parent = NSApp.keyWindow ?: NSApp.mainWindow;
        if (!parent || parent == picker) {
            parent = nil;
            for (NSWindow *window in NSApp.windows) {
                if (window != picker && window.isVisible && window.canBecomeMainWindow) {
                    parent = window;
                    break;
                }
            }
        }
        if (!parent || parent.attachedSheet) return 0;
        CFTimeInterval start = CACurrentMediaTime();
        baku_panel_prepare();
        showing = YES;
        selection = nil;
        // The standard sheet presentation forces a synchronous slide. Show
        // the AppKit panel without animation and attach it as a child instead.
        NSRect frame = parent.frame;
        NSSize size = picker.frame.size;
        [picker setFrameOrigin:NSMakePoint(round(NSMidX(frame)-size.width/2),
                                            round(NSMidY(frame)-size.height/2))];
        [parent addChildWindow:picker ordered:NSWindowAbove];
        picker.alphaValue = 1;
        [picker makeKeyAndOrderFront:nil];
        if (getenv("BAKU_PANEL_TIMING")) {
            fprintf(stderr, "Open panel: attached=%d visible=%d %.3f ms\n",
                    picker.parentWindow == parent, picker.isVisible, (CACurrentMediaTime() - start) * 1000);
        }
        return 1;
    }
}

// 0 pending, -1 cancelled, -2 unrepresentable path, otherwise UTF-8 length.
int32_t baku_panel_result(uint8_t *out, size_t capacity) {
    if (showing) return 0;
    NSUInteger n = selection.length;
    if (n && n <= capacity) [selection getBytes:out length:n];
    selection = nil;
    return !n ? -1 : n > capacity ? -2 : (int32_t)n;
}
