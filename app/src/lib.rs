slint::include_modules!();

use std::sync::{Arc, OnceLock};

use tokio::sync::Mutex;
use untis_core::Untis;

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

/// Shared app state. Network work runs on the tokio runtime; results are pushed back to
/// the UI thread with `upgrade_in_event_loop`.
#[derive(Default)]
struct State {
    untis: Mutex<Option<Untis>>,
}

pub fn run() {
    let ui = AppWindow::new().expect("create window");
    let state = Arc::new(State::default());

    let weak = ui.as_weak();
    ui.on_login(move || {
        let ui = weak.unwrap();
        let (server, school, user, pass) = (
            ui.get_server().to_string(),
            ui.get_school().to_string(),
            ui.get_username().to_string(),
            ui.get_password().to_string(),
        );
        ui.set_busy(true);
        ui.set_status("".into());
        let weak = weak.clone();
        let state = state.clone();
        runtime().spawn(async move {
            let result = async {
                let mut untis = Untis::new(&server, &school)?;
                let session = untis.login(&user, &pass).await?.clone();
                *state.untis.lock().await = Some(untis);
                Ok::<_, untis_core::Error>(session)
            }
            .await;
            let status = match result {
                Ok(s) => format!(
                    "Logged in. person {} (type {}), class {}",
                    s.person_id, s.person_type, s.klasse_id
                ),
                Err(e) => format!("Login failed: {e}"),
            };
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_busy(false);
                ui.set_status(status.into());
            });
        });
    });

    ui.run().expect("run event loop");
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("untisx"),
    );
    slint::android::init(app).expect("init slint android backend");
    run();
}
