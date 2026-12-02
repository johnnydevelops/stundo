//! Sign in with Microsoft 365: the school's WebUntis login in a `WKWebView`, presented
//! as a page sheet with a Cancel button. After every finished navigation on the school's
//! server the script from `platform::SSO_SCRIPT` runs; it posts `ok:<link>` or
//! `err:<code>` to the `stundo` message handler. The web view uses a non-persistent data
//! store, so no Microsoft or WebUntis cookies outlive the sheet.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, extern_class, msg_send, sel,
};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSString, NSURL, NSURLRequest};
use objc2_ui_kit::{
    UIAdaptivePresentationControllerDelegate, UIBarButtonItem, UIBarButtonSystemItem,
    UIModalPresentationStyle, UINavigationController, UIPresentationController, UIResponder,
    UIView, UIViewController,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationDelegate, WKScriptMessage, WKScriptMessageHandler,
    WKUserContentController, WKWebViewConfiguration, WKWebsiteDataStore,
};

// objc2-web-kit does not link WebKit on iOS by itself.
#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

// objc2-web-kit 0.3 only declares WKWebView for AppKit; this is the UIKit one.
extern_class!(
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WKWebView"]
    struct WKWebView;
);

impl WKWebView {
    fn new(mtm: MainThreadMarker, config: &WKWebViewConfiguration) -> Retained<Self> {
        let frame = CGRect::default();
        // SAFETY: -[WKWebView initWithFrame:configuration:].
        unsafe { msg_send![Self::alloc(mtm), initWithFrame: frame, configuration: config] }
    }
    fn url(&self) -> Option<Retained<NSURL>> {
        // SAFETY: -[WKWebView URL].
        unsafe { msg_send![self, URL] }
    }
    fn configuration(&self) -> Retained<WKWebViewConfiguration> {
        // SAFETY: -[WKWebView configuration] (returns a copy).
        unsafe { msg_send![self, configuration] }
    }
    fn set_navigation_delegate(&self, d: Option<&ProtocolObject<dyn WKNavigationDelegate>>) {
        // SAFETY: -[WKWebView setNavigationDelegate:] (weak).
        unsafe { msg_send![self, setNavigationDelegate: d] }
    }
    fn load(&self, url: &NSURL) {
        let request = NSURLRequest::requestWithURL(url);
        // SAFETY: -[WKWebView loadRequest:]; the WKNavigation result is not needed.
        let _: Option<Retained<WKNavigation>> = unsafe { msg_send![self, loadRequest: &*request] };
    }
    fn evaluate(&self, script: &NSString) {
        let none: *const AnyObject = std::ptr::null();
        // SAFETY: -[WKWebView evaluateJavaScript:completionHandler:] with a nil handler.
        unsafe { msg_send![self, evaluateJavaScript: script, completionHandler: none] }
    }
    fn stop(&self) {
        // SAFETY: -[WKWebView stopLoading].
        unsafe { msg_send![self, stopLoading] }
    }
}

use crate::platform::SsoCallback;

const HANDLER: &str = "stundo";

pub struct Ivars {
    prefix: String,
    script: String,
    done: RefCell<Option<SsoCallback>>,
    web: RefCell<Option<Retained<WKWebView>>>,
    sheet: RefCell<Option<Retained<UINavigationController>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "StundoSsoController"]
    #[ivars = Ivars]
    struct SsoController;

    unsafe impl NSObjectProtocol for SsoController {}

    unsafe impl WKScriptMessageHandler for SsoController {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive(&self, _ucc: &WKUserContentController, message: &WKScriptMessage) {
            // Only trust messages while the page is on the school's own server.
            if !self.on_school_page() {
                log::warn!("SSO message from an unexpected page ignored");
                return;
            }
            // SAFETY: the body of a message posted with a string is an NSString.
            let body = unsafe { message.body() };
            let Ok(text) = body.downcast::<NSString>() else {
                return;
            };
            let text = text.to_string();
            log::info!("SSO page answered ({})", text.split(':').next().unwrap_or(""));
            self.finish(match text.strip_prefix("ok:") {
                Some(link) => Ok(link.to_string()),
                None => Err(text.strip_prefix("err:").unwrap_or("network").to_string()),
            });
        }
    }

    unsafe impl WKNavigationDelegate for SsoController {
        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, web: &WKWebView, _nav: Option<&WKNavigation>) {
            if self.on_school_page() {
                web.evaluate(&NSString::from_str(&self.ivars().script));
            }
        }
    }

    unsafe impl UIAdaptivePresentationControllerDelegate for SsoController {
        /// Swiped down.
        #[unsafe(method(presentationControllerDidDismiss:))]
        fn did_dismiss(&self, _pc: &UIPresentationController) {
            self.finish(Err("cancelled".into()));
        }
    }

    impl SsoController {
        #[unsafe(method(cancel:))]
        fn cancel(&self, _sender: Option<&AnyObject>) {
            self.finish(Err("cancelled".into()));
        }
    }
);

thread_local! {
    /// The controller of the open sheet (UIKit holds delegates weakly).
    static CURRENT: RefCell<Option<Retained<SsoController>>> = const { RefCell::new(None) };
}

impl SsoController {
    fn on_school_page(&self) -> bool {
        let web = self.ivars().web.borrow();
        let Some(web) = web.as_ref() else {
            return false;
        };
        let url = web
            .url()
            .and_then(|u| u.absoluteString())
            .map(|s| s.to_string())
            .unwrap_or_default();
        url.starts_with(&self.ivars().prefix) && !url.contains("/oauth2/")
    }

    /// Reports once, closes the sheet and breaks the retain cycles.
    fn finish(&self, result: Result<String, String>) {
        let Some(done) = self.ivars().done.borrow_mut().take() else {
            return;
        };
        if let Some(web) = self.ivars().web.borrow_mut().take() {
            // SAFETY: plain WebKit calls on the main thread.
            unsafe {
                web.configuration()
                    .userContentController()
                    .removeScriptMessageHandlerForName(&NSString::from_str(HANDLER));
            }
            web.set_navigation_delegate(None);
            web.stop();
        }
        if let Some(sheet) = self.ivars().sheet.borrow_mut().take()
            && !sheet.isBeingDismissed()
        {
            sheet.dismissViewControllerAnimated_completion(true, None);
        }
        done(result);
        // Drop our own strong reference last (we may be running inside it).
        let me = CURRENT.with(|c| {
            let mut c = c.borrow_mut();
            if c.as_deref().is_some_and(|cur| std::ptr::eq(cur, self)) {
                c.take()
            } else {
                None
            }
        });
        drop(me);
    }
}

/// Presents the sheet. Returns false if there is no controller to present from.
pub fn present(
    mtm: MainThreadMarker,
    parent: Retained<UIViewController>,
    start_url: String,
    prefix: String,
    script: String,
    done: SsoCallback,
) -> bool {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(&start_url)) else {
        return false;
    };
    let this = SsoController::alloc(mtm).set_ivars(Ivars {
        prefix,
        script,
        done: RefCell::new(Some(done)),
        web: RefCell::new(None),
        sheet: RefCell::new(None),
    });
    // SAFETY: plain NSObject initialisation.
    let this: Retained<SsoController> = unsafe { msg_send![super(this), init] };

    // SAFETY: WebKit setup on the main thread with valid objects.
    let web = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        config.userContentController().addScriptMessageHandler_name(
            ProtocolObject::from_ref(&*this),
            &NSString::from_str(HANDLER),
        );
        WKWebView::new(mtm, &config)
    };
    web.set_navigation_delegate(Some(ProtocolObject::from_ref(&*this)));
    web.load(&url);

    let vc = UIViewController::new(mtm);
    vc.setView(Some(&web));
    vc.setTitle(Some(&NSString::from_str("Microsoft 365")));
    // SAFETY: the target is `this`, which implements `cancel:`.
    let cancel = unsafe {
        UIBarButtonItem::initWithBarButtonSystemItem_target_action(
            UIBarButtonItem::alloc(mtm),
            UIBarButtonSystemItem::Cancel,
            Some(&this),
            Some(sel!(cancel:)),
        )
    };
    vc.navigationItem().setLeftBarButtonItem(Some(&cancel));
    let nav =
        UINavigationController::initWithRootViewController(UINavigationController::alloc(mtm), &vc);
    // A page sheet on iPhone and iPad (no popover anchor needed).
    nav.setModalPresentationStyle(UIModalPresentationStyle::PageSheet);
    if let Some(pc) = nav.presentationController() {
        // SAFETY: the delegate (weak) is kept alive in CURRENT while the sheet is shown.
        unsafe { pc.setDelegate(Some(ProtocolObject::from_ref(&*this))) };
    }
    *this.ivars().web.borrow_mut() = Some(web);
    *this.ivars().sheet.borrow_mut() = Some(nav.clone());
    // A sheet left over from before counts as cancelled.
    if let Some(old) = CURRENT.with(|c| c.borrow_mut().replace(this)) {
        old.finish(Err("cancelled".into()));
    }
    parent.presentViewController_animated_completion(&nav, true, None);
    true
}

/// Developer builds: sends the open sheet the message its Cancel button sends
/// (`cancel:`), or dismisses it and sends what UIKit sends after a swipe-down
/// (`presentationControllerDidDismiss:`).
#[cfg(feature = "demo")]
pub fn test_close(swipe: bool) {
    let Some(this) = CURRENT.with(|c| c.borrow().clone()) else {
        log::info!("SSO test: no sheet open");
        return;
    };
    if swipe {
        let sheet = this.ivars().sheet.borrow().clone();
        if let Some(sheet) = sheet {
            sheet.dismissViewControllerAnimated_completion(false, None);
            if let Some(pc) = sheet.presentationController() {
                // SAFETY: the delegate method UIKit calls after an interactive dismissal.
                let _: () = unsafe { msg_send![&*this, presentationControllerDidDismiss: &*pc] };
            }
        }
    } else {
        let none: *const AnyObject = std::ptr::null();
        // SAFETY: the Cancel button's action.
        let _: () = unsafe { msg_send![&*this, cancel: none] };
    }
}
