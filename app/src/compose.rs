//! Writing messages and replies: recipient kinds the server allows, groups (classes),
//! people found by search, then sending. Anyone may write whom the school lets them.

use super::*;
use untis_core::compose::{MessagePermissions, NewMessage, Recipient, RecipientList};

/// The compose page's data (UI thread).
#[derive(Default)]
pub struct ComposeState {
    perms: Option<MessagePermissions>,
    option: usize,
    list: RecipientList,
    groups_on: Vec<bool>,
    /// People added one by one (search).
    people: Vec<Recipient>,
    results: Vec<Recipient>,
    /// Replying to this message.
    reply_to: Option<i64>,
    /// Ignores search results that arrive after a newer search.
    search_gen: u64,
}

fn option_label(tr: &Tr, o: &str) -> String {
    match o {
        "STUDENTS" => tr.compose_students.to_string(),
        "PARENTS" => tr.compose_parents.to_string(),
        "STAFF" => tr.compose_staff.to_string(),
        "TEACHER" | "TEACHERS" => tr.compose_teachers.to_string(),
        other => {
            let mut s = other.to_lowercase().replace('_', " ");
            if let Some(f) = s.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            s
        }
    }
}

/// Everyone the message goes to: the people added, plus the chosen groups' members.
fn recipients(c: &ComposeState) -> Vec<Recipient> {
    let mut out = c.people.clone();
    for (g, on) in c.list.groups.iter().zip(&c.groups_on) {
        if !*on {
            continue;
        }
        for id in &g.person_ids {
            if out.iter().any(|r| r.person_id == *id) {
                continue;
            }
            let known = c.list.people.iter().find(|p| p.person_id == *id).cloned();
            out.push(known.unwrap_or(Recipient { person_id: *id, ..Default::default() }));
        }
    }
    out
}

fn show(ui: &AppWindow) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    st(|s| {
        let c = &s.compose;
        let perms = c.perms.clone().unwrap_or_default();
        app.set_compose_options(model(perms.options.iter().map(|o| ss(option_label(&tr, o))).collect()));
        app.set_compose_option(c.option as i32);
        app.set_compose_groups(model(c.list.groups.iter().map(|g| ss(&g.title)).collect()));
        app.set_compose_groups_on(model(c.groups_on.clone()));
        let name = |r: &Recipient| if r.detail.is_empty() { r.name.clone() } else { format!("{} ({})", r.name, r.detail) };
        app.set_compose_results(model(c.results.iter().map(|r| ss(name(r))).collect()));
        app.set_compose_people(model(c.people.iter().map(|r| ss(&r.name)).collect()));
        app.set_compose_people_on(model(vec![true; c.people.len()]));
        let n = recipients(c).len();
        app.set_compose_ready(n > 0);
        app.set_compose_count(ss(if c.reply_to.is_some() || n == 0 {
            String::new()
        } else {
            Tr::x(&tr.compose_count, &n.to_string())
        }));
        app.set_compose_can_confirm(perms.can_request_confirmation);
        app.set_compose_can_forbid(perms.can_forbid_replies);
    });
}

/// Asks once per session whom the user may write to; shows "New message" if anyone.
pub fn load_permissions() {
    if st(|s| s.compose.perms.is_some()) {
        return;
    }
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => c.message_permissions().await,
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            let p = result.unwrap_or_default();
            ui.global::<App>().set_can_send_messages(!p.options.is_empty());
            st(|s| s.compose.perms = Some(p));
        });
    });
}

fn load_recipients() {
    let Some(option) = st(|s| s.compose.perms.as_ref().and_then(|p| p.options.get(s.compose.option).cloned())) else { return };
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => c.message_recipients(&option).await,
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            match result {
                Ok(list) => st(|s| {
                    s.compose.groups_on = vec![false; list.groups.len()];
                    s.compose.list = list;
                }),
                Err(e) => ui.global::<App>().set_compose_error(ss(error_text(&e, &tr(ui)))),
            }
            show(ui);
        });
    });
}

fn start(ui: &AppWindow, reply: Option<(i64, String)>) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    let back = app.get_screen();
    st(|s| {
        let perms = s.compose.perms.take();
        s.compose = ComposeState { perms, reply_to: reply.as_ref().map(|r| r.0), ..Default::default() };
    });
    app.set_compose_back(if back == Screen::Doc { Screen::Doc } else { Screen::List });
    app.set_compose_reply(reply.is_some());
    app.set_compose_title(ss(if reply.is_some() { &tr.compose_reply } else { &tr.compose_new }));
    app.set_compose_subject(ss(reply.as_ref().map(|r| if r.1.starts_with("Re:") { r.1.clone() } else { format!("Re: {}", r.1) }).unwrap_or_default()));
    app.set_compose_body(ss(""));
    app.set_compose_search(ss(""));
    app.set_compose_confirm(false);
    app.set_compose_forbid(false);
    app.set_compose_error(ss(""));
    app.set_compose_busy(false);
    show(ui);
    app.set_screen(Screen::Compose);
    if reply.is_none() {
        load_recipients();
    }
}

pub fn wire(ui: &AppWindow) {
    let app = ui.global::<App>();
    app.on_open_compose(|| {
        with_ui_now(|ui| start(ui, None));
    });
    app.on_reply_message(|| {
        let Some(m) = st(|s| s.doc_message.clone()) else { return };
        with_ui_now(|ui| start(ui, Some(m)));
    });
    app.on_compose_select_option(|i| {
        st(|s| {
            s.compose.option = i.max(0) as usize;
            s.compose.list = RecipientList::default();
            s.compose.groups_on.clear();
            s.compose.people.clear();
            s.compose.results.clear();
        });
        with_ui_now(|ui| {
            ui.global::<App>().set_compose_search(ss(""));
            show(ui);
        });
        load_recipients();
    });
    app.on_compose_toggle_group(|i| {
        st(|s| {
            if let Some(on) = s.compose.groups_on.get_mut(i as usize) {
                *on = !*on;
            }
        });
        with_ui_now(show);
    });
    app.on_compose_add(|i| {
        st(|s| {
            if let Some(r) = s.compose.results.get(i as usize).cloned()
                && !s.compose.people.iter().any(|p| p.person_id == r.person_id)
            {
                s.compose.people.push(r);
            }
            // Done with this search: clear it for the next name.
            s.compose.results.clear();
            s.compose.search_gen += 1;
        });
        with_ui_now(|ui| {
            ui.global::<App>().set_compose_search(ss(""));
            show(ui);
        });
    });
    app.on_compose_remove(|i| {
        st(|s| {
            if (i as usize) < s.compose.people.len() {
                s.compose.people.remove(i as usize);
            }
        });
        with_ui_now(show);
    });
    app.on_compose_search_changed(|text| {
        let text = text.trim().to_string();
        let (generation, option) = st(|s| {
            s.compose.search_gen += 1;
            (s.compose.search_gen, s.compose.perms.as_ref().and_then(|p| p.options.get(s.compose.option).cloned()))
        });
        if text.chars().count() < 2 {
            st(|s| s.compose.results.clear());
            with_ui_now(show);
            return;
        }
        let Some(option) = option else { return };
        runtime().spawn(async move {
            let handle = client();
            let mut guard = handle.lock().await;
            let result = match ensure(&mut guard).await {
                Ok(c) => c.search_recipients(&option, &text).await,
                Err(e) => Err(e),
            };
            drop(guard);
            on_ui(move |ui| {
                st(|s| {
                    if s.compose.search_gen == generation {
                        s.compose.results = result.unwrap_or_default().into_iter().take(20).collect();
                    }
                });
                show(ui);
            });
        });
    });
    app.on_compose_send(|| {
        let Some((subject, body, confirm, forbid)) = with_ui_now(|ui| {
            let app = ui.global::<App>();
            app.set_compose_busy(true);
            app.set_compose_error(ss(""));
            (app.get_compose_subject().to_string(), app.get_compose_body().to_string(), app.get_compose_confirm(), app.get_compose_forbid())
        }) else {
            return;
        };
        let (reply_to, message) = st(|s| {
            let c = &s.compose;
            let option = c.perms.as_ref().and_then(|p| p.options.get(c.option).cloned()).unwrap_or_default();
            (
                c.reply_to,
                NewMessage { option, people: recipients(c), subject: subject.clone(), content: body.clone(), request_confirmation: confirm, forbid_reply: forbid },
            )
        });
        runtime().spawn(async move {
            let handle = client();
            let mut guard = handle.lock().await;
            let result = match ensure(&mut guard).await {
                Ok(c) => match reply_to {
                    Some(id) => c.reply_message(id, &subject, &body).await,
                    None => c.send_message(&message).await,
                },
                Err(e) => Err(e),
            };
            drop(guard);
            on_ui(move |ui| {
                let app = ui.global::<App>();
                app.set_compose_busy(false);
                match result {
                    Ok(()) => {
                        let back = app.get_compose_back();
                        app.invoke_close_to(back);
                        // "Message sent" above the inbox.
                        let mut st_ = app.get_messages_state();
                        st_.note = ss(&tr(ui).compose_sent);
                        app.set_messages_state(st_);
                    }
                    Err(e) => app.set_compose_error(ss(error_text(&e, &tr(ui)))),
                }
            });
        });
    });
}
