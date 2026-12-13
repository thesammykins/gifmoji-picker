#import <InputMethodKit/InputMethodKit.h>
#import <Carbon/Carbon.h>

bool install_input(void) {
    NSFileManager *files = NSFileManager.defaultManager;
    NSURL *source = [NSBundle.mainBundle.bundleURL URLByAppendingPathComponent:@"Contents/Helpers/Shrug Input.app"];
    NSURL *folder = [files.homeDirectoryForCurrentUser URLByAppendingPathComponent:@"Library/Input Methods"];
    NSURL *target = [folder URLByAppendingPathComponent:@"Shrug Input.app"];
    if (![files createDirectoryAtURL:folder withIntermediateDirectories:YES attributes:nil error:nil]) return false;
    if ([files fileExistsAtPath:target.path]) {
        if (![[NSBundle bundleWithURL:target].bundleIdentifier isEqualToString:@"com.thesammykins.inputmethod.Shrug"]) return false;
        // Older helpers reject settings containing new preferences. Stage the update before swapping.
        NSURL *stage = [files URLForDirectory:NSItemReplacementDirectory inDomain:NSUserDomainMask
                             appropriateForURL:target create:YES error:nil];
        if (!stage) return false;
        NSURL *copy = [stage URLByAppendingPathComponent:source.lastPathComponent];
        BOOL updated = [files copyItemAtURL:source toURL:copy error:nil] &&
            [files replaceItemAtURL:target withItemAtURL:copy backupItemName:nil options:0 resultingItemURL:nil error:nil];
        [files removeItemAtURL:stage error:nil];
        if (!updated) return false;
    } else if (![files copyItemAtURL:source toURL:target error:nil]) {
        return false;
    }
    return TISRegisterInputSource((__bridge CFURLRef)target) == noErr;
}

bool input_active(void) {
    TISInputSourceRef current = TISCopyCurrentKeyboardInputSource();
    if (!current) return false;
    NSString *identifier = (__bridge NSString *)TISGetInputSourceProperty(current, kTISPropertyInputSourceID);
    bool active = [identifier isEqualToString:@"com.thesammykins.inputmethod.Shrug"];
    CFRelease(current);
    return active;
}

extern const char *shrug_trigger(void *, const char *, const char *);
extern const char *shrug_matches(void *, const char *);
static void *catalog;
static IMKCandidates *panel;
static NSRange current = {NSNotFound, 0};

@interface ShrugController : IMKInputController
@property(copy) NSString *trigger;
@property(copy) NSString *pending;
@property(copy) NSArray<NSArray<NSString *> *> *rows;
@property NSInteger index;
@end

@implementation ShrugController
- (void)finish:(NSString *)value client:(id<IMKTextInput>)client {
    self.pending = nil;
    self.rows = nil;
    [panel hide];
    if (value) [client insertText:value replacementRange:current];
}

- (void)commitComposition:(id)sender {
    [self finish:self.pending client:sender];
}

- (void)deactivateServer:(id)sender {
    [self commitComposition:sender];
    [super deactivateServer:sender];
}

- (NSArray *)candidates:(id)sender {
    NSMutableArray *labels = [NSMutableArray array];
    for (NSArray *row in self.rows) {
        [labels addObject:[NSString stringWithFormat:@"%@   %@%@", row[0], self.trigger, row[1]]];
    }
    return labels;
}

- (void)candidateSelected:(NSAttributedString *)candidate {
    NSUInteger i = [[self candidates:nil] indexOfObject:candidate.string];
    if (i < self.rows.count) [self finish:self.rows[i][0] client:self.client];
}

- (BOOL)handleEvent:(NSEvent *)event client:(id<IMKTextInput>)client {
    if (event.type != NSEventTypeKeyDown) return NO;
    if (event.modifierFlags & (NSEventModifierFlagControl | NSEventModifierFlagCommand | NSEventModifierFlagOption)) {
        if (self.pending) [self commitComposition:client];
        return NO;
    }
    NSString *key = event.characters;
    NSInteger count = self.rows.count;
    if (!self.pending) {
        if (key.length != 1 || [key characterAtIndex:0] > 127 || !ispunct([key characterAtIndex:0])) return NO;
        NSRunningApplication *app = NSWorkspace.sharedWorkspace.frontmostApplication;
        const char *trigger = shrug_trigger(catalog, app.localizedName.UTF8String ?: "", app.bundleIdentifier.UTF8String ?: "");
        if (!trigger) return NO;
        self.trigger = @(trigger);
        if (![self.trigger hasPrefix:key]) return NO;
        self.pending = key;
    } else if (count && (event.keyCode == 125 || event.keyCode == 126)) {
        self.index = (self.index + count + (event.keyCode == 125 ? 1 : -1)) % count;
        [panel selectCandidateWithIdentifier:[panel candidateIdentifierAtLineNumber:self.index]];
        return YES;
    } else if (count && (event.keyCode == 36 || event.keyCode == 76)) {
        [self finish:self.rows[self.index][0] client:client];
        return YES;
    } else if (event.keyCode == 51) {
        self.pending = [self.pending substringToIndex:self.pending.length - 1];
        if (!self.pending.length) { [self finish:@"" client:client]; return YES; }
    } else {
        static NSCharacterSet *valid;
        if (!valid) valid = [NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_+-"];
        BOOL allowed = key.length == 1 && (self.pending.length < self.trigger.length ? [self.trigger hasSuffix:key] : [valid characterIsMember:[key characterAtIndex:0]]);
        if (!allowed || self.pending.length >= 64) {
            [self commitComposition:client];
            return event.keyCode == 53;
        }
        self.pending = [self.pending stringByAppendingString:key];
    }
    self.index = 0;
    self.rows = nil;
    if (self.pending.length > self.trigger.length) {
        NSString *term = [self.pending substringFromIndex:self.trigger.length];
        const char *json = shrug_matches(catalog, term.UTF8String);
        NSData *data = [NSData dataWithBytes:json length:strlen(json)];
        self.rows = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
        if (!self.rows.count) { [self commitComposition:client]; return YES; }
    }
    [client setMarkedText:self.pending selectionRange:NSMakeRange(self.pending.length, 0) replacementRange:current];
    if (self.rows.count) {
        [panel updateCandidates];
        [panel show:kIMKLocateCandidatesBelowHint];
    } else [panel hide];
    return YES;
}
@end

void run_input(void *input) {
    @autoreleasepool {
        catalog = input;
        [NSApplication sharedApplication];
        NSBundle *bundle = NSBundle.mainBundle;
        static IMKServer *server;
        server = [[IMKServer alloc] initWithName:[bundle objectForInfoDictionaryKey:@"InputMethodConnectionName"] bundleIdentifier:bundle.bundleIdentifier];
        panel = [[IMKCandidates alloc] initWithServer:server panelType:kIMKSingleColumnScrollingCandidatePanel];
        [NSApp run];
    }
}
