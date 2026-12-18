#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <Carbon/Carbon.h>
#import <QuartzCore/QuartzCore.h>
#import <dlfcn.h>

extern bool shrug_permits(const char *, const char *);
extern const char *shrug_matches(const char *, size_t *, size_t *);
extern bool shrug_gifs(const char *, void *);
extern void shrug_preview(const char *, void *);
extern void shrug_download_gif(const char *, void *);
extern void shrug_show_settings(bool);
extern void shrug_inserted(const char *);
extern bool shrug_forget_key(const char *, bool, bool, bool, bool);
extern int shrug_forget(const char *);

bool inline_trusted(void) { return AXIsProcessTrusted(); }

static BOOL scopedAccess(void) {
    return [NSProcessInfo.processInfo isOperatingSystemAtLeastVersion:(NSOperatingSystemVersion){27, 3, 0}];
}

const char *permission_pane(void) {
    if (scopedAccess()) return "System & App Protection Override";
    if (@available(macOS 27, *)) return "Device Control and Data Access";
    return "Accessibility";
}

static BOOL permitted(NSString *bundle) {
    if (scopedAccess()) {
        // The target key was added after the 27.2 SDK.
        CFStringRef *key = dlsym(RTLD_DEFAULT, "kAXTrustedCheckOptionTargetBundleIdentifier");
        if (!key || !*key || !bundle.length) return NO;
        NSDictionary *options = @{(__bridge NSString *)*key: bundle};
        return AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
    }
    return inline_trusted();
}

bool can_try_textedit(void) { return permitted(@"com.apple.TextEdit"); }

void request_access(void) {
    NSDictionary *options = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @YES};
    AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
    [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"]];
}

static id attribute(AXUIElementRef field, CFStringRef key) {
    CFTypeRef value = NULL;
    AXUIElementCopyAttributeValue(field, key, &value);
    return CFBridgingRelease(value);
}

static id rangeValue(CFRange range) {
    return CFBridgingRelease(AXValueCreate(kAXValueCFRangeType, &range));
}

static id parameterized(AXUIElementRef field, CFStringRef key, id parameter) {
    if (!parameter) return nil;
    CFTypeRef value = NULL;
    AXUIElementCopyParameterizedAttributeValue(field, key, (__bridge CFTypeRef)parameter, &value);
    return CFBridgingRelease(value);
}

static id forRange(AXUIElementRef field, CFStringRef key, CFRange range) {
    return parameterized(field, key, rangeValue(range));
}

static BOOL unpack(id value, AXValueType type, void *out) {
    return value && CFGetTypeID((__bridge CFTypeRef)value) == AXValueGetTypeID() &&
        AXValueGetValue((__bridge AXValueRef)value, type, out);
}

static BOOL editable(AXUIElementRef field) {
    if (!field || IsSecureEventInputEnabled()) return NO;
    NSString *role = attribute(field, kAXRoleAttribute);
    if (![@[@"AXTextField", @"AXTextArea", @"AXComboBox"] containsObject:role] ||
        [attribute(field, kAXSubroleAttribute) isEqual:@"AXSecureTextField"]) return NO;
    Boolean writable = false;
    return AXUIElementIsAttributeSettable(field, kAXSelectedTextAttribute, &writable) == kAXErrorSuccess && writable &&
        AXUIElementIsAttributeSettable(field, kAXSelectedTextRangeAttribute, &writable) == kAXErrorSuccess && writable;
}

// AX offsets are UTF-16. Never request the full field or copy text to the pasteboard.
static NSString *shortcode(AXUIElementRef field, NSString *trigger, CFRange *range, CFIndex insertedAt, NSString *inserted) {
    CFRange selection;
    if (!unpack(attribute(field, kAXSelectedTextRangeAttribute), kAXValueCFRangeType, &selection) ||
        selection.length || selection.location < (CFIndex)trigger.length) return nil;
    CFIndex length = MIN(selection.location, 67);
    CFIndex start = selection.location - length;
    NSString *prefix = forRange(field, kAXStringForRangeParameterizedAttribute, CFRangeMake(start, length));
    if (![prefix isKindOfClass:NSString.class] || prefix.length != (NSUInteger)length) return nil;
    NSRange gap = [prefix rangeOfCharacterFromSet:NSCharacterSet.whitespaceAndNewlineCharacterSet options:NSBackwardsSearch];
    NSUInteger offset = gap.location == NSNotFound ? 0 : NSMaxRange(gap);
    // A second shortcut can directly follow our last insertion. Verify its
    // position and visible suffix rather than treating every colon as a trigger.
    if (inserted && insertedAt < selection.location) {
        CFIndex end = insertedAt + inserted.length;
        if (end > start && end <= selection.location) {
            NSUInteger n = MIN(inserted.length, (NSUInteger)(end - start));
            NSString *suffix = [prefix substringWithRange:NSMakeRange(end - start - n, n)];
            if ([inserted hasSuffix:suffix])
                offset = MAX(offset, (NSUInteger)(end - start));
        }
        if (insertedAt >= start && [prefix characterAtIndex:insertedAt - start] == NSAttachmentCharacter)
            offset = MAX(offset, (NSUInteger)(insertedAt - start + 1));
    }
    if (!offset && start) return nil;
    NSString *token = [prefix substringFromIndex:offset];
    if (![token hasPrefix:trigger] || token.length > 66) return nil;
    static NSCharacterSet *invalid;
    if (!invalid) invalid = [NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_+-"].invertedSet;
    NSString *term = [token substringFromIndex:trigger.length];
    if ([term rangeOfCharacterFromSet:invalid].location != NSNotFound) return nil;
    *range = CFRangeMake(start + offset, token.length);
    return token;
}

static NSPoint caretPoint(CGRect bounds) {
    CGFloat top = NSMaxY(NSScreen.screens.firstObject.frame);
    return NSMakePoint(bounds.origin.x, top - CGRectGetMaxY(bounds));
}

static NSScreen *caretScreen(NSPoint caret) {
    for (NSScreen *screen in NSScreen.screens) {
        if (NSPointInRect(caret, screen.frame)) return screen;
    }
    return NSScreen.mainScreen;
}

@interface Results : NSView
@end
@implementation Results
- (BOOL)isFlipped { return YES; }
@end

@interface InlinePanel : NSPanel
@end
@implementation InlinePanel
- (BOOL)canBecomeKeyWindow { return NO; }
@end

@interface Header : NSTextField
@end
@implementation Header
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)mouseDown:(NSEvent *)event { [self.window performWindowDragWithEvent:event]; }
- (void)drawRect:(NSRect)dirty {
    [super drawRect:dirty];
    [NSColor.tertiaryLabelColor setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(NSWidth(self.bounds)-35, NSMidY(self.bounds)-2, 30, 4) xRadius:2 yRadius:2] fill];
}
@end

@interface MatchButton : NSButton
@property(nonatomic, strong) CALayer *preview;
@end
@implementation MatchButton
- (void)showPreview:(NSImage *)image {
    CALayer *layer = [CALayer layer];
    layer.frame = [self.cell imageRectForBounds:self.bounds];
    layer.contents = image;
    layer.cornerRadius = 5;
    layer.masksToBounds = YES;
    [self.layer addSublayer:layer];
    self.preview = layer;
    if (NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) return;

    CABasicAnimation *fade = [CABasicAnimation animationWithKeyPath:@"opacity"];
    fade.fromValue = @0;
    CABasicAnimation *scale = [CABasicAnimation animationWithKeyPath:@"transform.scale"];
    scale.fromValue = @0.92;
    for (CABasicAnimation *animation in @[fade, scale]) {
        animation.toValue = @1;
        animation.duration = 0.18;
        animation.timingFunction = [CAMediaTimingFunction functionWithControlPoints:0.2 :0.75 :0.3 :1];
        [layer addAnimation:animation forKey:animation.keyPath];
    }
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)mouseMoved:(NSEvent *)event {
    if (self.action == @selector(choose:)) [NSApp sendAction:@selector(hover:) to:self.target from:self];
}
@end

// The worker owns the array until it hands it back to the main queue.
void append_gif(void *context, const char *url, const char *title, const char *preview) {
    NSMutableArray *items = (__bridge NSMutableArray *)context;
    [items addObject:@[url ? @(url) : @"", @(title), preview ? @(preview) : @""]];
}

void set_gif_data(void *context, const void *data, size_t length) {
    [(__bridge NSMutableData *)context appendBytes:data length:length];
}

static BOOL writeGIF(NSString *url, NSData *data) {
    NSPasteboardItem *item = [NSPasteboardItem new];
    if (data.length) [item setData:data forType:@"com.compuserve.gif"];
    if (![item setString:url forType:NSPasteboardTypeString]) return NO;
    NSPasteboard *board = NSPasteboard.generalPasteboard;
    [board clearContents];
    return [board writeObjects:@[item]];
}

bool copy_gif_item(const char *url, const void *data, size_t length) {
    return writeGIF(@(url), [NSData dataWithBytes:data length:length]);
}

// Invoke the target's standard Paste command, never a system-wide keystroke.
static id pasteCommand(AXUIElementRef app) {
    id bar = attribute(app, kAXMenuBarAttribute);
    if (!bar) return nil;
    for (id top in attribute((__bridge AXUIElementRef)bar, kAXChildrenAttribute)) {
        id menu = [attribute((__bridge AXUIElementRef)top, kAXChildrenAttribute) firstObject];
        if (!menu) continue;
        for (id item in attribute((__bridge AXUIElementRef)menu, kAXChildrenAttribute)) {
            AXUIElementRef command = (__bridge AXUIElementRef)item;
            if ([attribute(command, kAXMenuItemCmdCharAttribute) isEqual:@"V"] &&
                [attribute(command, kAXMenuItemCmdModifiersAttribute) isEqual:@0] &&
                [attribute(command, kAXEnabledAttribute) boolValue]) return item;
        }
    }
    return nil;
}

@interface Suggestions : NSObject {
    AXObserverRef observer;
    AXUIElementRef app, field;
    NSUInteger retries;
    CFMachPortRef navigation;
    pid_t pid;
    NSPanel *panel;
    NSScrollView *list;
    CGRect bounds;
    NSRect placed;
    BOOL dragged;
    Header *header;
    NSArray<MatchButton *> *buttons;
    NSArray<NSArray *> *rows, *localRows;
    NSUInteger gifIndex, generation;
    NSRange gifRows;
    BOOL loading, needsKey, pasting, chromium;
    NSString *token;
    NSString *inserted;
    CFIndex insertedAt;
    CFRange replacement;
    NSUInteger selected;
    BOOL refreshQueued, observingField;
}
@property(copy) NSString *trigger;
@property BOOL enabled;
- (void)applyTheme:(int)theme;
- (void)watch;
- (void)focus;
- (void)queueRefresh;
- (void)dismiss;
- (BOOL)forget:(CGEventRef)event;
- (BOOL)navigate:(int)key shift:(BOOL)shift;
@end

static void changed(AXObserverRef source, AXUIElementRef element, CFStringRef name, void *context) {
    (void)source;
    (void)element;
    Suggestions *suggestions = (__bridge Suggestions *)context;
    if (CFEqual(name, kAXFocusedUIElementChangedNotification) || CFEqual(name, kAXFocusedWindowChangedNotification) ||
        CFEqual(name, kAXUIElementDestroyedNotification)) [suggestions focus];
    else [suggestions queueRefresh];
}

// Only enabled while a list is visible. Text comes from AX, not keyboard events.
static CGEventRef navigate(CGEventTapProxy proxy, CGEventType type, CGEventRef event, void *context) {
    (void)proxy;
    Suggestions *suggestions = (__bridge Suggestions *)context;
    if (type == kCGEventTapDisabledByTimeout) [suggestions dismiss];
    if (type != kCGEventKeyDown) return event;
    CGEventFlags flags = CGEventGetFlags(event);
    if ((flags & (kCGEventFlagMaskShift | kCGEventFlagMaskCommand | kCGEventFlagMaskControl | kCGEventFlagMaskAlternate)) &&
        [suggestions forget:event]) return NULL;
    if (flags & (kCGEventFlagMaskCommand | kCGEventFlagMaskControl | kCGEventFlagMaskAlternate)) return event;
    return [suggestions navigate:(int)CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) shift:(flags & kCGEventFlagMaskShift) != 0] ? NULL : event;
}

@implementation Suggestions
- (instancetype)init {
    if (!(self = [super init])) return nil;
    panel = [[InlinePanel alloc] initWithContentRect:NSMakeRect(0, 0, 284, 216)
        styleMask:NSWindowStyleMaskNonactivatingPanel | NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
    panel.opaque = NO;
    panel.backgroundColor = NSColor.clearColor;
    panel.hasShadow = YES;
    panel.acceptsMouseMovedEvents = YES;
    panel.hidesOnDeactivate = NO;
    panel.level = NSPopUpMenuWindowLevel;
    panel.collectionBehavior = NSWindowCollectionBehaviorMoveToActiveSpace | NSWindowCollectionBehaviorFullScreenAuxiliary;
    NSView *content = [[NSView alloc] initWithFrame:panel.contentView.bounds];
    if (@available(macOS 26, *)) {
        NSGlassEffectView *glass = [[NSGlassEffectView alloc] initWithFrame:content.frame];
        glass.cornerRadius = 22;
        glass.contentView = content;
        panel.contentView = glass;
    } else {
        NSVisualEffectView *blur = [[NSVisualEffectView alloc] initWithFrame:content.frame];
        blur.material = NSVisualEffectMaterialPopover;
        blur.state = NSVisualEffectStateActive;
        blur.wantsLayer = YES;
        blur.layer.cornerRadius = 18;
        blur.layer.masksToBounds = YES;
        [blur addSubview:content];
        panel.contentView = blur;
    }
    content.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    content.wantsLayer = YES;
    content.layer.cornerRadius = 22;
    list = [[NSScrollView alloc] initWithFrame:content.bounds];
    list.drawsBackground = NO;
    list.documentView = [Results new];
    [content addSubview:list];
    header = [Header labelWithString:@""];
    header.frame = NSMakeRect(15, 179, 222, 26);
    header.font = [NSFont systemFontOfSize:14 weight:NSFontWeightMedium];
    header.usesSingleLineMode = NO;
    header.lineBreakMode = NSLineBreakByCharWrapping;
    header.cell.wraps = YES;
    header.autoresizingMask = NSViewMinYMargin;
    [content addSubview:header];
    NSButton *gear = [MatchButton buttonWithImage:[NSImage imageWithSystemSymbolName:@"gearshape" accessibilityDescription:@"Settings"] target:self action:@selector(settings:)];
    gear.bordered = NO;
    gear.frame = NSMakeRect(240, 176, 34, 34);
    gear.autoresizingMask = NSViewMinYMargin | NSViewMinXMargin;
    [content addSubview:gear];
    NSMutableArray *items = [NSMutableArray array];
    // Up to four local matches and five KLIPY results.
    for (int i = 0; i < 9; i++) {
        MatchButton *button = [MatchButton buttonWithTitle:@"" target:self action:@selector(choose:)];
        button.tag = i;
        button.imagePosition = NSImageLeft;
        button.imageScaling = NSImageScaleProportionallyDown;
        button.bordered = NO;
        button.alignment = NSTextAlignmentLeft;
        button.lineBreakMode = NSLineBreakByWordWrapping;
        button.cell.wraps = YES;
        button.focusRingType = NSFocusRingTypeNone;
        button.wantsLayer = YES;
        [button addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSZeroRect
            options:NSTrackingMouseMoved | NSTrackingActiveAlways | NSTrackingInVisibleRect owner:button userInfo:nil]];
        button.layer.cornerRadius = 14;
        [list.documentView addSubview:button];
        [items addObject:button];
    }
    buttons = items;
    [NSWorkspace.sharedWorkspace.notificationCenter addObserver:self selector:@selector(activated:) name:NSWorkspaceDidActivateApplicationNotification object:nil];
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(keyWindow:) name:NSWindowDidBecomeKeyNotification object:nil];
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(resigned:) name:NSWindowDidResignKeyNotification object:nil];
    return self;
}

- (void)applyTheme:(int)theme {
    panel.appearance = theme ? [NSAppearance appearanceNamed:theme == 1 ? NSAppearanceNameAqua : NSAppearanceNameDarkAqua] : nil;
}
- (void)activated:(NSNotification *)note { [self watch]; }
- (void)keyWindow:(NSNotification *)note { [self dismiss]; }
- (void)resigned:(NSNotification *)note {
    // A nonactivating launcher can return focus without an app switch.
    dispatch_async(dispatch_get_main_queue(), ^{ [self watch]; });
}
- (void)settings:(id)sender { [self dismiss]; shrug_show_settings(false); }
- (void)dismiss {
    if (navigation && CGEventTapIsEnabled(navigation)) CGEventTapEnable(navigation, false);
    if (panel.visible) [panel orderOut:nil];
    token = nil;
    pasting = NO;
    header.stringValue = @"";
    rows = nil;
    localRows = nil;
    generation++;
}

- (void)watch {
    inserted = nil;
    retries = 0;
    [self attach];
}

- (void)retry {
    if (retries >= 12) return;
    NSTimeInterval delay = retries == 0 ? 0.1 : retries == 1 ? 0.4 : 1.0;
    retries++;
    [self performSelector:@selector(attach) withObject:nil afterDelay:delay];
}

- (void)attach {
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(attach) object:nil];
    [self dismiss];
    observingField = NO;
    if (observer) {
        CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), kCFRunLoopCommonModes);
        CFRelease(observer); observer = NULL;
    }
    if (field) { CFRelease(field); field = NULL; }
    if (app) { CFRelease(app); app = NULL; }
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    if (!self.enabled || !front || !shrug_permits(front.localizedName.UTF8String ?: "", front.bundleIdentifier.UTF8String ?: "")) return;
    pid = front.processIdentifier;
    app = AXUIElementCreateApplication(pid);
    AXUIElementSetMessagingTimeout(app, 0.08);
    if (!permitted(front.bundleIdentifier)) {
        // Ask First needs an actual AX request. Only ask about app state,
        // never the focused field, until the per-app check succeeds.
        if (!retries && scopedAccess() && front.bundleIdentifier.length && inline_trusted())
            attribute(app, kAXFrontmostAttribute);
        [self retry];
        return;
    }
    // Chromium forks ship the same resources under differently named frameworks.
    NSString *framework = [front.executableURL.lastPathComponent stringByAppendingString:@" Framework.framework/Resources/chrome_100_percent.pak"];
    NSURL *frameworks = [front.bundleURL URLByAppendingPathComponent:@"Contents/Frameworks"];
    chromium = framework && [[frameworks URLByAppendingPathComponent:framework] checkResourceIsReachableAndReturnError:nil];
    // The first authorized attempt may be a retry after an Ask First dialog.
    if (chromium)
        AXUIElementSetAttributeValue(app, CFSTR("AXEnhancedUserInterface"), kCFBooleanTrue);
    if (AXObserverCreate(pid, changed, &observer) != kAXErrorSuccess) {
        [self retry];
        return;
    }
    CFRunLoopAddSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), kCFRunLoopCommonModes);
    AXError status = AXObserverAddNotification(observer, app, kAXFocusedUIElementChangedNotification, (__bridge void *)self);
    if (status != kAXErrorSuccess && status != kAXErrorNotificationUnsupported) {
        [self retry];
        return;
    }
    AXObserverAddNotification(observer, app, kAXFocusedWindowChangedNotification, (__bridge void *)self);
    [self focus];
}

- (void)focus {
    if (!app || !observer) return;
    if (![self authorized]) { [self dismiss]; [self retry]; return; }
    AXUIElementRef next = (__bridge_retained AXUIElementRef)attribute(app, kAXFocusedUIElementAttribute);
    // TextEdit repeats focus notifications while typing. Detaching here can
    // lose the second colon's value change between unsubscribe and subscribe.
    if (observingField && next && CFEqual(field, next)) {
        CFRelease(next);
        if (token) [self queueRefresh];
        return;
    }
    [self dismiss];
    observingField = NO;
    if (field) {
        if (!next || !CFEqual(field, next)) inserted = nil;
        AXObserverRemoveNotification(observer, field, kAXUIElementDestroyedNotification);
        AXObserverRemoveNotification(observer, field, kAXSelectedTextChangedNotification);
        AXObserverRemoveNotification(observer, field, kAXValueChangedNotification);
        CFRelease(field); field = NULL;
    }
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(attach) object:nil];
    field = next;
    if (!field) { [self retry]; return; }
    AXUIElementSetMessagingTimeout(field, 0.08);
    if (!editable(field)) {
        if (retries < (chromium ? 6 : 2)) [self retry];
        return;
    }
    AXObserverAddNotification(observer, field, kAXUIElementDestroyedNotification, (__bridge void *)self);
    AXError selection = AXObserverAddNotification(observer, field, kAXSelectedTextChangedNotification, (__bridge void *)self);
    AXError value = AXObserverAddNotification(observer, field, kAXValueChangedNotification, (__bridge void *)self);
    if (selection != kAXErrorSuccess && value != kAXErrorSuccess) {
        [self retry];
        return;
    }
    observingField = YES;
    if (retries) [self queueRefresh];
    retries = 0;
}

- (BOOL)authorized {
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    return self.enabled && front.processIdentifier == pid && permitted(front.bundleIdentifier);
}

- (BOOL)current {
    if (!field || NSApp.keyWindow || IsSecureEventInputEnabled() || ![self authorized]) return NO;
    id focused = attribute(app, kAXFocusedUIElementAttribute);
    return focused && CFEqual(field, (__bridge CFTypeRef)focused) && editable(field);
}

- (void)hover:(NSButton *)sender {
    if (pasting || (NSUInteger)sender.tag >= rows.count || (NSUInteger)sender.tag == selected) return;
    selected = sender.tag;
    [self highlight];
}

- (void)highlight {
    for (NSUInteger i = 0; i < buttons.count; i++) {
        MatchButton *button = buttons[i];
        button.hidden = i >= rows.count;
        if (button.hidden) continue;
        NSColor *blue = [NSColor colorWithSRGBRed:9/255. green:93/255. blue:187/255. alpha:1];
        button.layer.backgroundColor = (i == selected ? blue : NSColor.clearColor).CGColor;
        NSString *title = NSLocationInRange(i, gifRows) || ![rows[i][0] length] ? rows[i][1] : [NSString stringWithFormat:@"%@   %@", rows[i][0], rows[i][1]];
        NSMutableParagraphStyle *style = [NSMutableParagraphStyle new];
        style.firstLineHeadIndent = style.headIndent = 10;
        style.tailIndent = -10;
        button.attributedTitle = [[NSAttributedString alloc] initWithString:title attributes:@{
            NSFontAttributeName:header.font, NSParagraphStyleAttributeName:style,
            NSForegroundColorAttributeName:i == selected ? NSColor.whiteColor : NSColor.labelColor}];
        button.accessibilityLabel = title;
    }
}

// TextEdit can report both a selection and a value change for one edit.
- (void)queueRefresh {
    if (refreshQueued) return;
    refreshQueued = YES;
    dispatch_async(dispatch_get_main_queue(), ^{
        self->refreshQueued = NO;
        [self refresh];
    });
}

- (void)refresh {
    CFRange range;
    NSString *next = [self current] ? shortcode(field, self.trigger, &range, insertedAt, inserted) : nil;
    if (!next) { [self dismiss]; return; }
    BOOL fresh = !token || replacement.location != range.location;
    if (!fresh && [next isEqual:token]) return;
    NSString *term = [next substringFromIndex:self.trigger.length];
    pasting = NO;
    generation++;
    localRows = nil;
    loading = NO;
    gifRows = NSMakeRange(0, 0);
    gifIndex = NSNotFound;
    NSUInteger mixed = NSNotFound;
    const char *json = shrug_matches(term.UTF8String, &gifIndex, &mixed);
    NSMutableArray *matches = json ? [NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:json length:strlen(json)] options:NSJSONReadingMutableContainers error:NULL] : nil;
    if (gifIndex != NSNotFound && (mixed == NSNotFound || !matches.count)) {
        [matches insertObject:@[@"", [NSString stringWithFormat:@"Search KLIPY for “%@”", term]] atIndex:gifIndex];
    }
    rows = matches;
    if ([term.lowercaseString isEqual:@"settings"]) rows = @[@[@"⚙︎", @"settings"]];
    if (!rows.count) { [self dismiss]; return; }
    token = next;
    replacement = range;
    selected = 0;
    [self present:fresh];
    if (mixed != NSNotFound && token) {
        NSUInteger request = generation;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 200 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
            if (request == self->generation && [self validSelection]) [self searchGIFsAt:mixed];
        });
    }
}

- (void)present:(BOOL)fresh {
    CFRange range = replacement;
    if (fresh) {
        dragged = NO;
        id rect = forRange(field, kAXBoundsForRangeParameterizedAttribute, CFRangeMake(range.location, 1));
        if (!unpack(rect, kAXValueCGRectType, &bounds) || bounds.size.height <= 0) {
            rect = forRange(field, kAXBoundsForRangeParameterizedAttribute, CFRangeMake(range.location + range.length, 0));
            if (!unpack(rect, kAXValueCGRectType, &bounds) || bounds.size.height <= 0) {
                // Rich web editors can return empty rectangles for every numeric range.
                id markers = attribute(field, CFSTR("AXSelectedTextMarkerRange"));
                rect = parameterized(field, CFSTR("AXBoundsForTextMarkerRange"), markers);
                if (!unpack(rect, kAXValueCGRectType, &bounds) || bounds.size.height <= 0) { [self dismiss]; return; }
            }
        }
    } else if (!NSEqualRects(panel.frame, placed)) {
        dragged = YES;
    }
    NSPoint caret = caretPoint(bounds);
    NSScreen *display = dragged ? panel.screen : caretScreen(caret);
    NSRect screen = NSInsetRect(display.visibleFrame, 6, 6);
    CGFloat fontSize = MAX(15, [NSFont preferredFontForTextStyle:NSFontTextStyleBody options:@{}].pointSize + 2);
    header.font = [NSFont systemFontOfSize:fontSize];
    NSMutableParagraphStyle *heading = [NSMutableParagraphStyle new];
    heading.tailIndent = -42;
    heading.lineBreakMode = NSLineBreakByCharWrapping;
    NSString *query = localRows ? @"Powered by KLIPY" : [token substringFromIndex:self.trigger.length];
    if (!localRows && gifRows.length) query = [query stringByAppendingString:@"   ·   Powered by KLIPY"];
    header.attributedStringValue = [[NSAttributedString alloc] initWithString:query attributes:@{
        NSParagraphStyleAttributeName:heading, NSFontAttributeName:header.font, NSForegroundColorAttributeName:NSColor.labelColor}];
    [self highlight];
    CGFloat width = MAX(308, [query sizeWithAttributes:@{NSFontAttributeName:header.font}].width + 112);
    for (MatchButton *button in buttons) {
        [button.preview removeFromSuperlayer];
        button.preview = nil;
        if (button.hidden) continue;
        button.image = nil;
        if (NSLocationInRange(button.tag, gifRows)) {
            button.image = [[NSImage alloc] initWithSize:NSMakeSize(60, 38)];
        }
        width = MAX(width, button.attributedTitle.size.width + (button.image ? 112 : 48));
    }
    width = MIN(ceil(width), MIN(NSWidth(screen), 36 * fontSize));
    CGFloat height = 0;
    for (MatchButton *button in buttons) {
        if (button.hidden) continue;
        NSSize limit = NSMakeSize(width - (button.image ? 88 : 24), CGFLOAT_MAX);
        NSRect text = [button.attributedTitle boundingRectWithSize:limit options:NSStringDrawingUsesLineFragmentOrigin | NSStringDrawingUsesFontLeading];
        CGFloat h = MAX(40, ceil(NSHeight(text)) + 14);
        button.frame = NSMakeRect(0, height, width - 12, h);
        height += h + 2;
    }
    CGFloat head = MAX(42, ceil([header.cell cellSizeForBounds:NSMakeRect(0, 0, width - 62, CGFLOAT_MAX)].height) + 20);
    NSSize size = NSMakeSize(width, MIN(height + head + 6, NSHeight(screen)));
    NSPoint origin = NSMakePoint(caret.x, caret.y - size.height - 5);
    if (origin.y < NSMinY(screen)) origin.y = caret.y + bounds.size.height + 5;
    if (dragged) origin = NSMakePoint(NSMinX(panel.frame), NSMaxY(panel.frame) - size.height);
    origin.x = MAX(NSMinX(screen), MIN(origin.x, NSMaxX(screen) - width));
    origin.y = MAX(NSMinY(screen), MIN(origin.y, NSMaxY(screen) - size.height));
    [panel setFrame:(NSRect){origin, size} display:NO];
    placed = panel.frame;
    [panel.effectiveAppearance performAsCurrentDrawingAppearance:^{
        self->header.superview.layer.backgroundColor = [NSColor.windowBackgroundColor colorWithAlphaComponent:0.94].CGColor;
    }];
    header.frame = NSMakeRect(15, size.height - head + 10, width - 62, head - 20);
    list.frame = NSMakeRect(6, 6, width - 12, size.height - head - 6);
    [list.documentView setFrameSize:NSMakeSize(width - 12, height)];
    [list.documentView scrollPoint:buttons[selected].frame.origin];
    if (!panel.visible) [panel orderFrontRegardless];
    if (!navigation) {
        navigation = CGEventTapCreate(kCGSessionEventTap, kCGHeadInsertEventTap, kCGEventTapOptionDefault,
            CGEventMaskBit(kCGEventKeyDown), navigate, (__bridge void *)self);
        if (!navigation) return;
        CFRunLoopSourceRef source = CFMachPortCreateRunLoopSource(NULL, navigation, 0);
        CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
        CFRelease(source);
    }
    if (!CGEventTapIsEnabled(navigation)) CGEventTapEnable(navigation, true);
}

- (BOOL)validSelection {
    CFRange range;
    return [self current] && [token isEqual:shortcode(field, self.trigger, &range, insertedAt, inserted)] && range.location == replacement.location;
}

- (void)searchGIFsAt:(NSUInteger)position {
    if (loading) return;
    BOOL mixed = position != NSNotFound;
    if (!mixed) {
        if (!localRows) localRows = rows;
        selected = 0;
        rows = @[@[@"", @"Searching KLIPY…"]];
        [self present:NO];
    }
    loading = YES;
    needsKey = NO;
    NSString *query = [token substringFromIndex:self.trigger.length];
    NSUInteger request = ++generation;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSMutableArray *items = [NSMutableArray array];
        bool key = shrug_gifs(query.UTF8String, (__bridge void *)items);
        dispatch_async(dispatch_get_main_queue(), ^{
            if (request != self->generation) return;
            if (![self validSelection]) { [self dismiss]; return; }
            self->loading = NO;
            BOOL found = [items.firstObject[0] length] > 0;
            self->gifRows = NSMakeRange(mixed ? position : 0, found ? items.count : 0);
            if (mixed) {
                NSMutableArray *combined = [self->rows mutableCopy];
                if (![combined.firstObject[0] length]) [combined removeAllObjects];
                if (!found) {
                    if (combined.count && self->selected >= self->gifIndex) self->selected++;
                    [combined insertObject:@[@"", [NSString stringWithFormat:@"Search KLIPY for “%@”", query]] atIndex:self->gifIndex];
                } else {
                    if (combined.count && self->selected >= position) self->selected += items.count;
                    [combined insertObjects:items atIndexes:[NSIndexSet indexSetWithIndexesInRange:self->gifRows]];
                }
                self->rows = combined;
            } else {
                self->needsKey = key;
                self->rows = items;
            }
            [self present:NO];
            for (NSUInteger i = 0; i < items.count; i++) {
                NSString *url = items[i][2];
                if (!url.length) continue;
                dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
                    NSMutableData *data = [NSMutableData data];
                    shrug_preview(url.UTF8String, (__bridge void *)data);
                    if (!data.length) return;
                    dispatch_async(dispatch_get_main_queue(), ^{
                        if (request != self->generation) return;
                        NSImage *image = [[NSImage alloc] initWithData:data];
                        if (!image) return;
                        image.size = NSMakeSize(60, 38);
                        [self->buttons[self->gifRows.location + i] showPreview:image];
                    });
                });
            }
        });
    });
}

- (void)didInsert:(NSString *)value {
    inserted = value;
    insertedAt = replacement.location;
    // Some editors rebuild the input during paste without a focus change.
    dispatch_async(dispatch_get_main_queue(), ^{
        if (self->inserted && self->observer && ![self current]) {
            [self focus];
            [self queueRefresh];
        }
    });
    shrug_inserted(value.UTF8String);
}

- (BOOL)pasteGIF:(NSData *)gif url:(NSString *)value command:(id)paste {
    if (!paste || !writeGIF(value, gif)) return NO;
    AXError result = AXUIElementPerformAction((__bridge AXUIElementRef)paste, kAXPressAction);
    if (result == kAXErrorSuccess) [self didInsert:value];
    // Don't insert a second copy when a timeout leaves the outcome unknown.
    return result == kAXErrorSuccess || result == kAXErrorCannotComplete;
}

// Chromium acknowledges AXSelectedText writes without changing the DOM. Wait
// for the renderer to confirm the exact selection before committing Unicode.
- (void)commitWebText:(NSString *)value shortcut:(NSString *)shortcut paste:(id)paste gif:(NSData *)gif attempts:(int)attempts {
    if (![self current]) return;
    CFRange selection;
    if (!unpack(attribute(field, kAXSelectedTextRangeAttribute), kAXValueCFRangeType, &selection)) return;
    if (selection.length == 0 && selection.location == replacement.location + replacement.length && attempts) {
        id target = (__bridge id)field;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
            if (target == (__bridge id)self->field && !self->token)
                [self commitWebText:value shortcut:shortcut paste:paste gif:gif attempts:attempts - 1];
        });
        return;
    }
    if (selection.location != replacement.location || selection.length != replacement.length ||
        ![shortcut isEqual:forRange(field, kAXStringForRangeParameterizedAttribute, selection)]) return;
    if ([self pasteGIF:gif url:value command:paste]) return;
    NSMutableData *characters = [NSMutableData dataWithLength:value.length * sizeof(UniChar)];
    [value getCharacters:characters.mutableBytes range:NSMakeRange(0, value.length)];
    for (int down = 1; down >= 0; down--) {
        CGEventRef event = CGEventCreateKeyboardEvent(NULL, value.length ? 0 : kVK_Delete, down);
        if (!event) return;
        CGEventSetFlags(event, 0);
        if (value.length) CGEventKeyboardSetUnicodeString(event, value.length, characters.bytes);
        CGEventPostToPid(pid, event);
        CFRelease(event);
    }
    if (value.length) [self didInsert:value]; else shrug_show_settings(false);
}

- (BOOL)replace:(NSString *)value gif:(NSData *)gif {
    id paste = gif.length ? pasteCommand(app) : nil;
    if (gif.length && ![self validSelection]) { [self dismiss]; return NO; }
    BOOL settings = !localRows && [[token substringFromIndex:self.trigger.length].lowercaseString isEqual:@"settings"];
    NSString *shortcut = token;
    [self dismiss];
    if (AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute, (__bridge CFTypeRef)rangeValue(replacement)) != kAXErrorSuccess) return NO;
    if (chromium) {
        [self commitWebText:settings ? @"" : value shortcut:shortcut paste:paste gif:gif attempts:10];
        return YES;
    }
    // TextEdit can accept an autocorrection and collapse our selection as we set it.
    CFRange selectedRange;
    if (!unpack(attribute(field, kAXSelectedTextRangeAttribute), kAXValueCFRangeType, &selectedRange)) return NO;
    if (!selectedRange.length) {
        CFIndex length = selectedRange.location - replacement.location;
        if (length < replacement.length || length > replacement.length + 1 || ![self current]) return NO;
        CFRange corrected = CFRangeMake(replacement.location, length);
        NSString *text = forRange(field, kAXStringForRangeParameterizedAttribute, corrected);
        if (![text isKindOfClass:NSString.class] || ![text hasPrefix:self.trigger] || [text hasSuffix:@" "] ||
            ![[text.lowercaseString stringByReplacingOccurrencesOfString:@" " withString:@""] isEqual:shortcut.lowercaseString]) return NO;
        replacement = corrected;
        shortcut = text;
        if (AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute, (__bridge CFTypeRef)rangeValue(replacement)) != kAXErrorSuccess ||
            !unpack(attribute(field, kAXSelectedTextRangeAttribute), kAXValueCFRangeType, &selectedRange)) return NO;
    }
    if (selectedRange.location != replacement.location || selectedRange.length != replacement.length ||
        ![shortcut isEqual:forRange(field, kAXStringForRangeParameterizedAttribute, selectedRange)]) return NO;
    if ([self pasteGIF:gif url:value command:paste]) return YES;
    if (AXUIElementSetAttributeValue(field, kAXSelectedTextAttribute, (__bridge CFStringRef)(settings ? @"" : value)) != kAXErrorSuccess) {
        AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute, (__bridge CFTypeRef)rangeValue(CFRangeMake(replacement.location + replacement.length, 0)));
        return NO;
    }
    if (settings) shrug_show_settings(false); else [self didInsert:value];
    return YES;
}

- (BOOL)insertLinkOnly:(BOOL)linkOnly {
    if (![self validSelection]) { [self dismiss]; return NO; }
    if (localRows && needsKey) { [self dismiss]; shrug_show_settings(true); return YES; }
    if (![rows[selected][0] length]) {
        [self searchGIFsAt:NSNotFound];
        return YES;
    }
    NSString *value = rows[selected][0];
    if (!NSLocationInRange(selected, gifRows) || linkOnly) return [self replace:value gif:nil];
    if (pasting) return YES;
    pasting = YES;
    header.stringValue = @"Loading GIF…";
    NSUInteger request = ++generation;
    NSInteger clipboard = NSPasteboard.generalPasteboard.changeCount;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSMutableData *data = [NSMutableData data];
        shrug_download_gif(value.UTF8String, (__bridge void *)data);
        dispatch_async(dispatch_get_main_queue(), ^{
            if (request != self->generation) return;
            if (![self validSelection]) { [self dismiss]; return; }
            [self replace:value gif:clipboard == NSPasteboard.generalPasteboard.changeCount ? data : nil];
        });
    });
    return YES;
}

- (void)choose:(NSButton *)sender {
    if (pasting) return;
    selected = sender.tag;
    [self insertLinkOnly:NO];
}
- (BOOL)forget:(CGEventRef)event {
    if (!panel.visible || selected >= rows.count) return NO;
    CGEventFlags flags = CGEventGetFlags(event);
    NSString *name;
    switch (CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode)) {
        case kVK_Delete: name = @"backspace"; break;
        case kVK_ForwardDelete: name = @"delete"; break;
        case kVK_Space: name = @"space"; break;
        default: name = [NSEvent eventWithCGEvent:event].charactersIgnoringModifiers;
    }
    if (!name.length || !shrug_forget_key(name.UTF8String, (flags & kCGEventFlagMaskControl) != 0,
        (flags & kCGEventFlagMaskCommand) != 0, (flags & kCGEventFlagMaskAlternate) != 0,
        (flags & kCGEventFlagMaskShift) != 0)) return NO;
    if (![self validSelection]) { [self dismiss]; return NO; }
    if (pasting || localRows || NSLocationInRange(selected, gifRows) ||
        CGEventGetIntegerValueField(event, kCGKeyboardEventAutorepeat)) return YES;
    NSString *value = rows[selected][0];
    if (!value.length || [value isEqual:@"⚙︎"]) return YES;
    int result = shrug_forget(value.UTF8String);
    if (result < 0) NSBeep();
    if (result > 0) {
        NSUInteger index = selected;
        token = nil;
        [self refresh];
        if (rows.count) {
            selected = MIN(index, rows.count - 1);
            [self highlight];
        }
    }
    return YES;
}
- (BOOL)navigate:(int)key shift:(BOOL)shift {
    if (!rows.count) return NO;
    BOOL enter = key == kVK_Return || key == kVK_ANSI_KeypadEnter;
    if (shift && !(enter && NSLocationInRange(selected, gifRows))) return NO;
    if (enter) return [self insertLinkOnly:shift];
    if (key != kVK_Escape && key != kVK_UpArrow && key != kVK_DownArrow) return NO;
    if (![self validSelection]) { [self dismiss]; return NO; }
    if (key == kVK_Escape && localRows) {
        pasting = NO;
        generation++;
        rows = localRows;
        localRows = nil;
        loading = NO;
        gifRows = NSMakeRange(0, 0);
        selected = gifIndex;
        [self present:NO];
    } else if (key == kVK_Escape) [self dismiss];
    else if (!pasting) {
        selected = (selected + rows.count + (key == kVK_DownArrow ? 1 : -1)) % rows.count;
        [self highlight];
        [buttons[selected] scrollRectToVisible:buttons[selected].bounds];
    }
    return YES;
}
@end

static Suggestions *suggestions;
void dismiss_inline(void) { [suggestions dismiss]; }
void configure_inline(bool enabled, const char *trigger, int theme) {
    if (!suggestions) suggestions = [Suggestions new];
    suggestions.trigger = @(trigger);
    [suggestions applyTheme:theme];
    suggestions.enabled = enabled;
    [suggestions watch];
}
