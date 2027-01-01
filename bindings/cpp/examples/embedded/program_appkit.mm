// A page of an application that exists already: the window, its list and its loop are
// those of any program of AppKit, and the page "Appearance" comes from Nativane.
#import <AppKit/AppKit.h>

#include <nativane/appkit.hpp>

#include <cstdlib>

#include "page.hpp"

namespace {

nativane::running page;

/// Gives a page the room beside the list. The window gets no smaller than the page needs.
void arrange(NSView* content, NSView* list, NSView* view)
{
    view.translatesAutoresizingMaskIntoConstraints = NO;
    [NSLayoutConstraint activateConstraints:@[
        [view.leadingAnchor constraintEqualToAnchor:list.trailingAnchor],
        [view.trailingAnchor constraintEqualToAnchor:content.trailingAnchor],
        [view.topAnchor constraintEqualToAnchor:content.topAnchor],
        [view.bottomAnchor constraintEqualToAnchor:content.bottomAnchor],
    ]];
}

// snippet: embedded-appkit
/// Adds the page that Nativane shows, to the right of the list.
nativane::running add_appearance(NSView* content, NSView* list)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        NSView* const view = appearance(ui).widget();
        [content addSubview:view];
        arrange(content, list, view);
    });
}
// end: embedded-appkit

} // namespace

/// Knows the pages, and shows the one that is chosen in the list.
@interface Preferences
    : NSObject <NSApplicationDelegate, NSTableViewDataSource, NSTableViewDelegate>
@property(copy) NSArray<NSView*>* pages;
@end

@implementation Preferences
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication*)sender
{
    (void)sender;
    return YES;
}
- (NSInteger)numberOfRowsInTableView:(NSTableView*)table
{
    (void)table;
    return 2;
}
- (NSView*)tableView:(NSTableView*)table
    viewForTableColumn:(NSTableColumn*)column
                   row:(NSInteger)row
{
    (void)table;
    (void)column;
    return [NSTextField labelWithString:row == 0 ? @"General" : @"Appearance"];
}
- (void)tableViewSelectionDidChange:(NSNotification*)notification
{
    const NSInteger chosen = static_cast<NSTableView*>(notification.object).selectedRow;
    [self.pages enumerateObjectsUsingBlock:^(NSView* view, NSUInteger number, BOOL*) {
        view.hidden = static_cast<NSInteger>(number) != chosen;
    }];
}
@end

int main()
{
    @autoreleasepool {
        NSApplication* const program = NSApplication.sharedApplication;
        // The tests of the examples leave the screen to whoever works at the Mac.
        const bool is_in_background = std::getenv("NATIVANE_BACKGROUND") != nullptr;
        program.activationPolicy = is_in_background ? NSApplicationActivationPolicyAccessory
                                                    : NSApplicationActivationPolicyRegular;
        Preferences* const preferences = [[Preferences alloc] init];
        program.delegate = preferences;
        NSWindow* const window = [[NSWindow alloc]
            initWithContentRect:NSMakeRect(0, 0, 560, 320)
                      styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
                                | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                        backing:NSBackingStoreBuffered
                          defer:YES];
        window.releasedWhenClosed = NO;
        window.title = @"Preferences";

        NSTableView* const table = [[NSTableView alloc] init];
        NSTableColumn* const column = [[NSTableColumn alloc] initWithIdentifier:@"page"];
        column.width = 150;
        [table addTableColumn:column];
        table.headerView = nil;
        table.dataSource = preferences;
        table.delegate = preferences;
        NSScrollView* const list =
            [[NSScrollView alloc] initWithFrame:NSMakeRect(0, 0, 160, 320)];
        list.autoresizingMask = NSViewHeightSizable;
        list.documentView = table;
        [window.contentView addSubview:list];

        NSTextField* const general = [NSTextField labelWithString:@"A page of AppKit"];
        // A label would rather have the window as low as itself.
        [general setContentHuggingPriority:1
                            forOrientation:NSLayoutConstraintOrientationVertical];
        [window.contentView addSubview:general];
        arrange(window.contentView, list, general);
        page = add_appearance(window.contentView, list);
        if (!page)
            return 1;
        preferences.pages = @[ general, window.contentView.subviews.lastObject ];
        [table reloadData];
        [table selectRowIndexes:[NSIndexSet indexSetWithIndex:1] byExtendingSelection:NO];

        [window center];
        if (is_in_background) {
            [window orderBack:nil];
        } else {
            [window makeKeyAndOrderFront:nil];
            [program activateIgnoringOtherApps:YES];
        }
        // Ends the process, and the page before it.
        [program run];
    }
    return 0;
}
