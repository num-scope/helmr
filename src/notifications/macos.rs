use block2::{DynBlock, RcBlock};
use objc2::{
    ClassType, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{Bool, ProtocolObject},
};
use objc2_foundation::{NSBundle, NSError, NSObject, NSObjectProtocol, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions as Auth, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions as Presentation, UNNotificationRequest, UNNotificationSound,
    UNUserNotificationCenter as SystemCenter, UNUserNotificationCenterDelegate,
};
use std::{sync::mpsc, time::Duration};

define_class!(
    // SAFETY: Stateless NSObject subclass. macOS may call the delegate on any queue.
    #[unsafe(super = NSObject)]
    pub struct HelmrNotificationDelegate;

    unsafe impl NSObjectProtocol for HelmrNotificationDelegate {}
    unsafe impl UNUserNotificationCenterDelegate for HelmrNotificationDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _: &SystemCenter,
            _: &UNNotification,
            complete: &DynBlock<dyn Fn(Presentation)>,
        ) {
            complete.call((Presentation::Banner | Presentation::List | Presentation::Sound,));
        }
    }
);

fn bundled() -> bool {
    let bundle = NSBundle::mainBundle();
    bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
}

// The system retains its delegate weakly. Keep the owner alive across the CPUI event loop.
pub fn install() -> Option<Retained<HelmrNotificationDelegate>> {
    autoreleasepool(|_| {
        if !bundled() {
            return None;
        }
        // SAFETY: The delegate inherits NSObject's +new and has no custom ivars.
        let delegate: Retained<HelmrNotificationDelegate> =
            unsafe { msg_send![HelmrNotificationDelegate::class(), new] };
        SystemCenter::currentNotificationCenter()
            .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        Some(delegate)
    })
}

pub(super) fn deliver(title: &str, body: &str) -> Result<(), &'static str> {
    autoreleasepool(|_| {
        if !bundled() {
            return Err(tr!("notification-needs-app"));
        }
        let center = SystemCenter::currentNotificationCenter();
        let (tx, rx) = mpsc::channel();
        let permission = RcBlock::new(move |allowed: Bool, error: *mut NSError| {
            let _ = tx.send(if !error.is_null() {
                Err(tr!("notification-request-failed"))
            } else if !allowed.as_bool() {
                Err(tr!("notification-permission-hint"))
            } else {
                Ok(())
            });
        });
        center.requestAuthorizationWithOptions_completionHandler(
            Auth::Alert | Auth::Sound,
            &permission,
        );
        rx.recv_timeout(Duration::from_secs(120))
            .map_err(|_| tr!("notification-request-timeout"))??;

        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let id = NSString::from_str(&uuid::Uuid::new_v4().to_string());
        let request =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
        let (tx, rx) = mpsc::channel();
        let submitted = RcBlock::new(move |error: *mut NSError| {
            let _ = tx.send(error.is_null());
        });
        center.addNotificationRequest_withCompletionHandler(&request, Some(&submitted));
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(true) => Ok(()),
            _ => Err(tr!("notification-denied")),
        }
    })
}
