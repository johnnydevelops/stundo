//! Sign in with Microsoft 365: the school's WebUntis login in a `WKWebView`, presented
//! as a page sheet with a Cancel button. After every finished navigation on the school's
//! server the script from `platform::SSO_SCRIPT` runs; it posts `ok:<link>` or
//! `err:<code>` to the `stundo` message handler. The web view uses a non-persistent data
//! store, so no Microsoft or WebUntis cookies outlive the sheet.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSString, NSURL, NSURLRequest};
use objc2_ui_kit::{
    UIAdaptivePresentationControllerDelegate, UIBarButtonItem, UIBarButtonSystemItem,
    UIModalPresentationStyle, UINavigationController, UIPresentationController, UIViewController,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationDelegate, WKScriptMessage, WKScriptMessageHandler,
    WKUserContentController, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};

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
                let script = NSString::from_str(&self.ivars().script);
                // SAFETY: evaluating a script without a completion handler.
                unsafe { web.evaluateJavaScript_completionHandler(&script, None) };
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
        // SAFETY: reading the current URL.
        let url = unsafe { web.URL() }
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
                web.setNavigationDelegate(None);
                web.stopLoading();
            }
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
        let web = WKWebView::initWithFrame_configuration(
            WKWebView::alloc(mtm),
            CGRect::default(),
            &config,
        );
        web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*this)));
        web.loadRequest(&NSURLRequest::requestWithURL(&url));
        web
    };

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
        pc.setDelegate(Some(ProtocolObject::from_ref(&*this)));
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
