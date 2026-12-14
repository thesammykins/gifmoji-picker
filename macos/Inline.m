#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <Carbon/Carbon.h>

extern bool shrug_permits(const char *, const char *);
extern const char *shrug_matches(const char *);
extern void shrug_show_settings(void);
extern void shrug_inserted(void);

bool inline_trusted(void) { return AXIsProcessTrusted(); }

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

static id forRange(AXUIElementRef field, CFStringRef key, CFRange range) {
    CFTypeRef value = NULL;
    AXUIElementCopyParameterizedAttributeValue(field, key, (__bridge CFTypeRef)rangeValue(range), &value);
    return CFBridgingRelease(value);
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
static NSString *shortcode(AXUIElementRef field, NSString *trigger, CFRange *range) {
    CFRange selection;
    if (!unpack(attribute(field, kAXSelectedTextRangeAttribute), kAXValueCFRangeType, &selection) ||
        selection.length || selection.location < (CFIndex)trigger.length) return nil;
    CFIndex length = MIN(selection.location, 67);
    CFIndex start = selection.location - length;
    NSString *prefix = forRange(field, kAXStringForRangeParameterizedAttribute, CFRangeMake(start, length));
    if (![prefix isKindOfClass:NSString.class] || prefix.length != (NSUInteger)length) return nil;
    NSRange gap = [prefix rangeOfCharacterFromSet:NSCharacterSet.whitespaceAndNewlineCharacterSet options:NSBackwardsSearch];
    if (gap.location == NSNotFound && start) return nil;
    NSUInteger offset = gap.location == NSNotFound ? 0 : NSMaxRange(gap);
    NSString *token = [prefix substringFromIndex:offset];
    if (![token hasPrefix:trigger] || token.length > 66) return nil;
    static NSCharacterSet *invalid;
    if (!invalid) invalid = [NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_+-"].invertedSet;
    NSString *term = [token substringFromIndex:trigger.length];
    if ([term rangeOfCharacterFromSet:invalid].location != NSNotFound) return nil;
    *range = CFRangeMake(start + offset, token.length);
    return token;
}

static NSPoint originForCaret(CGRect bounds, NSSize size) {
    CGFloat top = NSMaxY(NSScreen.screens.firstObject.frame);
    NSPoint caret = NSMakePoint(bounds.origin.x, top - CGRectGetMaxY(bounds));
    NSScreen *display = NSScreen.mainScreen;
    for (NSScreen *screen in NSScreen.screens) {
        if (NSPointInRect(caret, screen.frame)) { display = screen; break; }
    }
    NSRect frame = NSInsetRect(display.visibleFrame, 6, 6);
    CGFloat y = caret.y - size.height - 5;
    if (y < NSMinY(frame)) y = caret.y + bounds.size.height + 5;
    return NSMakePoint(MAX(NSMinX(frame), MIN(caret.x, NSMaxX(frame) - size.width)),
                       MAX(NSMinY(frame), MIN(y, NSMaxY(frame) - size.height)));
}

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
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(187, 8, 30, 4) xRadius:2 yRadius:2] fill];
}
@end

@interface MatchButton : NSButton
@end
@implementation MatchButton
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)mouseMoved:(NSEvent *)event {
    if (self.action == @selector(choose:)) [NSApp sendAction:@selector(hover:) to:self.target from:self];
}
@end

@interface Suggestions : NSObject {
    AXObserverRef observer;
    AXUIElementRef app, field;
    CFMachPortRef navigation;
    pid_t pid;
    NSPanel *panel;
    Header *header;
    NSArray<MatchButton *> *buttons;
    NSArray<NSArray<NSString *> *> *rows;
    NSString *token;
    CFRange replacement;
    NSUInteger selected;
    BOOL refreshQueued;
}
@property(copy) NSString *trigger;
@property BOOL enabled;
- (void)applyTheme:(int)theme;
- (void)watch;
- (void)focus;
- (void)queueRefresh;
- (void)dismiss;
- (BOOL)navigate:(int)key;
@end

static void changed(AXObserverRef source, AXUIElementRef element, CFStringRef name, void *context) {
    (void)source;
    (void)element;
    Suggestions *suggestions = (__bridge Suggestions *)context;
    if (CFEqual(name, kAXFocusedUIElementChangedNotification)) [suggestions focus];
    else [suggestions queueRefresh];
}

// Only enabled while a list is visible. Text comes from AX, not keyboard events.
static CGEventRef navigate(CGEventTapProxy proxy, CGEventType type, CGEventRef event, void *context) {
    (void)proxy;
    Suggestions *suggestions = (__bridge Suggestions *)context;
    if (type == kCGEventTapDisabledByTimeout) [suggestions dismiss];
    if (type != kCGEventKeyDown) return event;
    if (CGEventGetFlags(event) & (kCGEventFlagMaskCommand | kCGEventFlagMaskControl | kCGEventFlagMaskAlternate | kCGEventFlagMaskShift)) return event;
    return [suggestions navigate:(int)CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode)] ? NULL : event;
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
    header = [Header labelWithString:@""];
    header.frame = NSMakeRect(15, 179, 222, 26);
    header.font = [NSFont systemFontOfSize:14 weight:NSFontWeightMedium];
    header.lineBreakMode = NSLineBreakByTruncatingTail;
    header.autoresizingMask = NSViewMinYMargin;
    [content addSubview:header];
    NSButton *gear = [MatchButton buttonWithImage:[NSImage imageWithSystemSymbolName:@"gearshape" accessibilityDescription:@"Settings"] target:self action:@selector(settings:)];
    gear.bordered = NO;
    gear.frame = NSMakeRect(240, 176, 34, 34);
    gear.autoresizingMask = NSViewMinYMargin;
    [content addSubview:gear];
    NSMutableArray *items = [NSMutableArray array];
    for (int i = 0; i < 4; i++) {
        MatchButton *button = [MatchButton buttonWithTitle:@"" target:self action:@selector(choose:)];
        button.tag = i;
        button.frame = NSMakeRect(6, 134 - i * 42, 272, 40);
        button.autoresizingMask = NSViewMinYMargin;
        button.bordered = NO;
        button.alignment = NSTextAlignmentLeft;
        button.lineBreakMode = NSLineBreakByTruncatingTail;
        button.focusRingType = NSFocusRingTypeNone;
        button.wantsLayer = YES;
        [button addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSZeroRect
            options:NSTrackingMouseMoved | NSTrackingActiveAlways | NSTrackingInVisibleRect owner:button userInfo:nil]];
        button.layer.cornerRadius = 14;
        [content addSubview:button];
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
- (void)settings:(id)sender { [self dismiss]; shrug_show_settings(); }
- (void)dismiss {
    if (navigation && CGEventTapIsEnabled(navigation)) CGEventTapEnable(navigation, false);
    if (panel.visible) [panel orderOut:nil];
    token = nil;
    header.stringValue = @"";
    rows = nil;
}

- (void)watch {
    [self dismiss];
    if (observer) {
        CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), kCFRunLoopCommonModes);
        CFRelease(observer); observer = NULL;
    }
    if (field) { CFRelease(field); field = NULL; }
    if (app) { CFRelease(app); app = NULL; }
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    if (!self.enabled || !inline_trusted() || !front || !shrug_permits(front.localizedName.UTF8String ?: "", front.bundleIdentifier.UTF8String ?: "")) return;
    pid = front.processIdentifier;
    if (AXObserverCreate(pid, changed, &observer) != kAXErrorSuccess) return;
    app = AXUIElementCreateApplication(pid);
    AXUIElementSetMessagingTimeout(app, 0.08);
    CFRunLoopAddSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), kCFRunLoopCommonModes);
    AXObserverAddNotification(observer, app, kAXFocusedUIElementChangedNotification, (__bridge void *)self);
    [self focus];
}

- (void)focus {
    [self dismiss];
    if (field) {
        AXObserverRemoveNotification(observer, field, kAXSelectedTextChangedNotification);
        AXObserverRemoveNotification(observer, field, kAXValueChangedNotification);
        CFRelease(field); field = NULL;
    }
    if (!app) return;
    field = (__bridge_retained AXUIElementRef)attribute(app, kAXFocusedUIElementAttribute);
    if (!field) return;
    AXUIElementSetMessagingTimeout(field, 0.08);
    if (!editable(field)) return;
    AXObserverAddNotification(observer, field, kAXSelectedTextChangedNotification, (__bridge void *)self);
    AXObserverAddNotification(observer, field, kAXValueChangedNotification, (__bridge void *)self);
}

- (BOOL)current {
    if (!field || NSApp.keyWindow || IsSecureEventInputEnabled() || NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier != pid) return NO;
    id focused = attribute(app, kAXFocusedUIElementAttribute);
    return focused && CFEqual(field, (__bridge CFTypeRef)focused) && editable(field);
}

- (void)hover:(NSButton *)sender {
    if ((NSUInteger)sender.tag >= rows.count || (NSUInteger)sender.tag == selected) return;
    selected = sender.tag;
    [self highlight];
}

- (void)highlight {
    for (NSUInteger i = 0; i < buttons.count; i++) {
        MatchButton *button = buttons[i];
        button.hidden = i >= rows.count;
        if (button.hidden) continue;
        button.layer.backgroundColor = (i == selected ? NSColor.systemBlueColor : NSColor.clearColor).CGColor;
        button.contentTintColor = i == selected ? NSColor.whiteColor : NSColor.labelColor;
        button.font = [NSFont systemFontOfSize:15];
        button.title = [NSString stringWithFormat:@"   %@   %@%@", rows[i][0], self.trigger, rows[i][1]];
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
    NSString *next = [self current] ? shortcode(field, self.trigger, &range) : nil;
    if (!next) { [self dismiss]; return; }
    BOOL fresh = !token || replacement.location != range.location;
    if (!fresh && [next isEqual:token]) return;
    NSString *term = [next substringFromIndex:self.trigger.length];
    const char *json = shrug_matches(term.UTF8String);
    rows = json ? [NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:json length:strlen(json)] options:0 error:NULL] : nil;
    if ([term.lowercaseString isEqual:@"settings"]) rows = @[@[@"⚙︎", @"settings"]];
    if (!rows.count) { [self dismiss]; return; }
    NSSize size = NSMakeSize(284, 48 + 42 * rows.count);
    NSPoint origin = NSMakePoint(NSMinX(panel.frame), NSMaxY(panel.frame) - size.height);
    if (fresh) {
        CGRect bounds;
        id rect = forRange(field, kAXBoundsForRangeParameterizedAttribute, CFRangeMake(range.location, 1));
        if (!unpack(rect, kAXValueCGRectType, &bounds) || bounds.size.height <= 0) {
            rect = forRange(field, kAXBoundsForRangeParameterizedAttribute, CFRangeMake(range.location + range.length, 0));
            if (!unpack(rect, kAXValueCGRectType, &bounds) || bounds.size.height <= 0) { [self dismiss]; return; }
        }
        origin = originForCaret(bounds, size);
    }
    token = next;
    replacement = range;
    selected = 0;
    header.stringValue = token.length > 19 ? [[token substringToIndex:18] stringByAppendingString:@"…"] : token;
    [panel setFrame:(NSRect){origin, size} display:NO];
    [self highlight];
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
    return [self current] && [token isEqual:shortcode(field, self.trigger, &range)] && range.location == replacement.location;
}

- (BOOL)insert {
    if (![self validSelection]) { [self dismiss]; return NO; }
    NSString *value = rows[selected][0];
    BOOL settings = [[token substringFromIndex:self.trigger.length].lowercaseString isEqual:@"settings"];
    [self dismiss];
    if (AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute, (__bridge CFTypeRef)rangeValue(replacement)) != kAXErrorSuccess) return NO;
    if (AXUIElementSetAttributeValue(field, kAXSelectedTextAttribute, (__bridge CFStringRef)(settings ? @"" : value)) != kAXErrorSuccess) {
        AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute, (__bridge CFTypeRef)rangeValue(CFRangeMake(replacement.location + replacement.length, 0)));
        return NO;
    }
    if (settings) shrug_show_settings(); else shrug_inserted();
    return YES;
}

- (void)choose:(NSButton *)sender { selected = sender.tag; [self insert]; }
- (BOOL)navigate:(int)key {
    if (!rows.count) return NO;
    if (key == kVK_Return || key == kVK_ANSI_KeypadEnter) return [self insert];
    if (key != kVK_Escape && key != kVK_UpArrow && key != kVK_DownArrow) return NO;
    if (![self validSelection]) { [self dismiss]; return NO; }
    if (key == kVK_Escape) [self dismiss];
    else {
        selected = (selected + rows.count + (key == kVK_DownArrow ? 1 : -1)) % rows.count;
        [self highlight];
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
