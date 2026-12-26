//! The document picker of iOS. What is outside the app can only be read while
//! the picker's permission lasts, so the caller copies what was chosen.

use std::{cell::RefCell, path::PathBuf};

use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, ProtocolObject},
    DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSURL};
use objc2_ui_kit::{UIApplication, UIDocumentPickerDelegate, UIDocumentPickerViewController};
use objc2_uniform_type_identifiers::{UTTypeFolder, UTTypeItem};

/// Gets the chosen path, or `None` when the user cancels.
pub type Done = Box<dyn FnOnce(Option<PathBuf>)>;

struct Ivars {
    done: RefCell<Option<Done>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and `Delegate` has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Delegate;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the signatures are the ones of the protocol.
    unsafe impl UIDocumentPickerDelegate for Delegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            let Some(done) = self.ivars().done.borrow_mut().take() else {
                return;
            };
            let Some(url) = urls.firstObject() else {
                done(None);
                return;
            };
            // SAFETY: balanced by the stop call below.
            let scoped = unsafe { url.startAccessingSecurityScopedResource() };
            done(url.path().map(|path| PathBuf::from(path.to_string())));
            if scoped {
                // SAFETY: access was started above.
                unsafe { url.stopAccessingSecurityScopedResource() };
            }
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _picker: &UIDocumentPickerViewController) {
            if let Some(done) = self.ivars().done.borrow_mut().take() {
                done(None);
            }
        }
    }
);

thread_local! {
    // The picker only keeps a weak reference to its delegate.
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
}

/// Shows the picker. Returns false when there is nowhere to show it.
pub fn pick(folder: bool, done: Done) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let application = UIApplication::sharedApplication(mtm);
    // Spark has a single window and does not use scenes.
    #[allow(deprecated)]
    let root = application.keyWindow().and_then(|w| w.rootViewController());
    let Some(root) = root else {
        return false;
    };

    let delegate = Delegate::alloc(mtm).set_ivars(Ivars {
        done: RefCell::new(Some(done)),
    });
    // SAFETY: the designated initializer of NSObject.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };

    // SAFETY: the constants are defined by the framework.
    let kind = unsafe {
        if folder {
            UTTypeFolder
        } else {
            UTTypeItem
        }
    };
    let types = NSArray::from_slice(&[kind]);
    let picker = UIDocumentPickerViewController::initForOpeningContentTypes(
        UIDocumentPickerViewController::alloc(mtm),
        &types,
    );
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.with(|kept| *kept.borrow_mut() = Some(delegate));
    root.presentViewController_animated_completion(&picker, true, None);
    true
}
