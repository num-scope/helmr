//! winit 0.30 clears a committed composition at the end of keyDown. A commit
//! from a candidate click or asynchronous IME has no matching keyDown, so the
//! next keystroke gets discarded. Finish just those commits before returning
//! to AppKit, even if the next key is already queued.

use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{msg_send, sel};
use objc2_foundation::{MainThreadMarker, NSRange};
use std::cell::Cell;
use std::mem::transmute;
use std::sync::OnceLock;

type KeyDown = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);
type InsertText = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, NSRange);
static ORIGINAL: OnceLock<(KeyDown, InsertText)> = OnceLock::new();

thread_local! {
    static HANDLING_KEY: Cell<*mut AnyObject> = const { Cell::new(std::ptr::null_mut()) };
}

unsafe extern "C-unwind" fn key_down(view: *mut AnyObject, cmd: Sel, event: *mut AnyObject) {
    let previous = HANDLING_KEY.replace(view);
    // SAFETY: Forward AppKit's arguments unchanged to the saved implementation.
    unsafe { (ORIGINAL.get().unwrap().0)(view, cmd, event) };
    HANDLING_KEY.set(previous);
}

unsafe extern "C-unwind" fn insert_text(
    view: *mut AnyObject,
    cmd: Sel,
    text: *mut AnyObject,
    range: NSRange,
) {
    // SAFETY: The receiver is the live WinitView, which implements NSTextInputClient.
    unsafe {
        (ORIGINAL.get().unwrap().1)(view, cmd, text, range);
        if HANDLING_KEY.get() != view {
            let marked: bool = msg_send![view, hasMarkedText];
            if marked {
                let _: () = msg_send![view, unmarkText];
            }
        }
    }
}

// Called after CPUI attaches its own insertText handler to the first window.
pub fn install() {
    if ORIGINAL.get().is_some() || MainThreadMarker::new().is_none() {
        return;
    }
    let Some(class) = AnyClass::get(c"WinitView") else {
        return;
    };
    // Only wrap methods defined on this class, never an inherited NSView method.
    let methods = class.instance_methods();
    let method = |selector| methods.iter().copied().find(|m| m.name() == selector);
    let (Some(key), Some(insert)) = (
        method(sel!(keyDown:)),
        method(sel!(insertText:replacementRange:)),
    ) else {
        return;
    };
    if class
        .verify_sel::<(*mut AnyObject,), ()>(key.name())
        .is_err()
        || class
            .verify_sel::<(*mut AnyObject, NSRange), ()>(insert.name())
            .is_err()
        || class.verify_sel::<(), Bool>(sel!(hasMarkedText)).is_err()
        || class.verify_sel::<(), ()>(sel!(unmarkText)).is_err()
    {
        return;
    }
    // SAFETY: The checked signatures include all explicit arguments. Both
    // wrappers preserve the receiver, selector and original call chain.
    unsafe {
        let originals = (
            transmute::<Imp, KeyDown>(key.implementation()),
            transmute::<Imp, InsertText>(insert.implementation()),
        );
        if ORIGINAL.set(originals).is_ok() {
            key.set_implementation(transmute::<KeyDown, Imp>(key_down));
            insert.set_implementation(transmute::<InsertText, Imp>(insert_text));
        }
    }
}
