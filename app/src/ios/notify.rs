//! Local notifications through `UNUserNotificationCenter`. The system delivers them
//! while the app is in the background or not running; the delegate below shows them as
//! banners while the app is in the foreground too.

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{NSArray, NSCalendar, NSCalendarUnit, NSDate, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNCalendarNotificationTrigger, UNMutableNotificationContent,
    UNNotification, UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationSound,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "StundoNotificationDelegate"]
    struct NotificationDelegate;

    unsafe impl NSObjectProtocol for NotificationDelegate {}

    unsafe impl UNUserNotificationCenterDelegate for NotificationDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            completion: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            completion.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }
    }
);

impl NotificationDelegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        // SAFETY: plain NSObject initialisation.
        unsafe { msg_send![super(this), init] }
    }
}

fn center() -> Retained<UNUserNotificationCenter> {
    UNUserNotificationCenter::currentNotificationCenter()
}

/// Sets the foreground-presentation delegate. Must happen before launch finishes.
pub fn install_delegate() {
    let delegate = NotificationDelegate::new();
    center().setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The center holds its delegate weakly: keep ours for the app's lifetime.
    std::mem::forget(delegate);
}

pub fn request_permission() {
    let done = RcBlock::new(|granted: Bool, error: *mut NSError| {
        if granted.as_bool() {
            log::info!("notifications allowed");
        } else if let Some(e) = unsafe { error.as_ref() } {
            log::warn!("notification permission: {}", e.localizedDescription());
        } else {
            log::info!("notifications not allowed");
        }
    });
    center().requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert
            | UNAuthorizationOptions::Sound
            | UNAuthorizationOptions::Badge,
        &done,
    );
}

pub fn schedule(id: i64, at_unix: i64, title: &str, body: &str) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));

    // A calendar trigger (rather than an interval) follows the wall clock, so the
    // reminder still comes at the set local time after time zone or clock changes.
    let date = NSDate::dateWithTimeIntervalSince1970(at_unix as f64);
    let units = NSCalendarUnit::Year
        | NSCalendarUnit::Month
        | NSCalendarUnit::Day
        | NSCalendarUnit::Hour
        | NSCalendarUnit::Minute
        | NSCalendarUnit::Second;
    let components = NSCalendar::currentCalendar().components_fromDate(units, &date);
    let trigger = UNCalendarNotificationTrigger::triggerWithDateMatchingComponents_repeats(
        &components,
        false,
    );
    // The same identifier replaces an earlier request.
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&id.to_string()),
        &content,
        Some(&trigger),
    );
    let done = RcBlock::new(move |error: *mut NSError| {
        if let Some(e) = unsafe { error.as_ref() } {
            log::warn!(
                "notification {id} not scheduled: {}",
                e.localizedDescription()
            );
        }
    });
    center().addNotificationRequest_withCompletionHandler(&request, Some(&done));
}

pub fn cancel(id: i64) {
    let ids = NSArray::from_retained_slice(&[NSString::from_str(&id.to_string())]);
    center().removePendingNotificationRequestsWithIdentifiers(&ids);
}
