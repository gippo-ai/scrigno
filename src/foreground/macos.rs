//! macOS: the workspace knows which application is in front.

use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};

pub(super) struct Screen;

impl super::Desk for Screen {
    type Program = Retained<NSRunningApplication>;

    fn other_in_front(&self) -> Option<Self::Program> {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .filter(|app| *app != NSRunningApplication::currentApplication())
    }

    fn ours(&self) -> bool {
        NSRunningApplication::currentApplication().isActive()
    }

    fn bring(&self, program: Self::Program) {
        // from macOS 14 the one in front says who comes next; before, it only had to ask
        if let Some(main) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(main);
            if app.respondsToSelector(sel!(yieldActivationToApplication:)) {
                app.yieldActivationToApplication(&program);
            }
        }
        program.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}
