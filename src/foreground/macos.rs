//! macOS: the workspace knows which application is in front.
#![allow(
    unsafe_code,
    reason = "one window has to become a panel, which the window library cannot make"
)]

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol};
use objc2::{ClassType, MainThreadMarker, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSPanel, NSRunningApplication, NSWindow, NSWindowCollectionBehavior,
    NSWindowStyleMask, NSWorkspace,
};

pub(super) struct Screen;

impl super::Desk for Screen {
    type Program = Retained<NSRunningApplication>;

    fn other_in_front(&self) -> Option<Self::Program> {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .filter(|app| *app != NSRunningApplication::currentApplication())
    }

    fn ours(&self) -> bool {
        // the quick search has the keyboard while the program below is still the active one
        NSRunningApplication::currentApplication().isActive()
            || MainThreadMarker::new().is_some_and(|main| NSApplication::sharedApplication(main).keyWindow().is_some())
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

/// Over a program in full screen macOS shows no ordinary window of another one, wherever it says it may go: only a panel that
/// does not activate its application. Such a panel has the keyboard while the program below stays the one in front.
pub(super) fn show_over_everything(title: &str) -> bool {
    let Some(main) = MainThreadMarker::new() else {
        return false;
    };
    let windows = NSApplication::sharedApplication(main).windows();
    let Some(window) = windows.iter().find(|w| w.title().to_string() == title) else {
        return false;
    };
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::MoveToActiveSpace
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    as_a_panel(&window, |panel| {
        panel.setStyleMask(panel.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        panel.setHidesOnDeactivate(false);
        panel.makeKeyAndOrderFront(None);
    })
}

/// Run `f` while `window` is of the class `NSPanel`; whether it could be. Only a panel takes the style above, and winit 0.30 makes
/// none. What the style changes is kept by the window server, so the window is itself again at once: winit, which has to
/// close it, never sees another class.
fn as_a_panel(window: &NSWindow, f: impl FnOnce(&NSWindow)) -> bool {
    /// Puts the class back, whatever happens in between.
    struct Back<'a>(&'a AnyObject, &'static AnyClass);
    impl Drop for Back<'_> {
        fn drop(&mut self) {
            // SAFETY: the class this same object had until `as_a_panel` changed it.
            unsafe { AnyObject::set_class(self.0, self.1) };
        }
    }
    let object: &AnyObject = window.as_ref();
    let own = object.class();
    if own.instance_size() != NSPanel::class().instance_size() {
        return false;
    }
    // SAFETY: on the main thread, the only one that touches windows (`MainThreadMarker` in the caller). Both classes are
    // `NSWindow` with the same size, just checked: winit's adds no data, only answers to whether the window may have the
    // keyboard, and a panel with a title bar gives the same. `Back` undoes it before anyone else holds the window.
    unsafe { AnyObject::set_class(object, NSPanel::class()) };
    let _back = Back(object, own);
    f(window);
    true
}
