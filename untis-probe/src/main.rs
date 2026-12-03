//! Developer CLI for exploring WebUntis endpoints with the credentials in `.env`.
//!
//! ```text
//! untis-probe schools <query>
//! untis-probe login
//! untis-probe sso                              # sign-in options (Microsoft 365)
//! untis-probe rpc <method> [json-params]
//! untis-probe get <path> [key=value ...]       # cookie session
//! untis-probe bearer <path> [key=value ...]    # JWT bearer
//! untis-probe check [demo [parent]]             # run every typed view
//! ```

use anyhow::{Context, Result, bail};
use chrono::{Datelike, Days, Local, NaiveDate, NaiveTime};
use serde_json::Value;
use untis_core::{Backend, Client, Demo, ElementType, Untis};

fn env(key: &str) -> Result<String> {
    std::env::var(key).with_context(|| format!("{key} missing from .env"))
}

fn query_pairs(args: &[String]) -> Vec<(String, String)> {
    args.iter()
        .filter_map(|a| {
            a.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
        })
        .collect()
}

async fn client() -> Result<Untis> {
    let mut untis = Untis::new(&env("UNTIS_SERVER")?, &env("UNTIS_SCHOOL")?)?;
    untis
        .login(&env("UNTIS_USER")?, &env("UNTIS_PASS")?)
        .await?;
    Ok(untis)
}

#[tokio::main]
async fn main() -> Result<()> {
    // Search upward so it works from any crate dir.
    dotenvy::dotenv().ok();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        bail!("usage: untis-probe <schools|login|rpc|intern|get|bearer> ...");
    };
    let out: Value = match cmd.as_str() {
        "schools" => serde_json::to_value(untis_core::search_schools(&args[1..].join(" ")).await?)?,
        "login" => serde_json::to_value(client().await?.session())?,
        "sso" => {
            let i = untis_core::sso_info(&env("UNTIS_SERVER")?, &env("UNTIS_SCHOOL")?).await?;
            serde_json::json!({
                "office365": i.office365,
                "office365LoginUrl": i.office365_login_url,
                "hidePasswordLogin": i.hide_password_login,
            })
        }
        "rpc" => {
            let params = match args.get(2) {
                Some(p) => serde_json::from_str(p)?,
                None => serde_json::json!({}),
            };
            client().await?.rpc(&args[1], params).await?
        }
        "intern" => {
            // untis-probe intern <method> ['{"json": "params"}'] [--write]
            // Mobile JSON-RPC (jsonrpc_intern.do) with the OTP auth object. Only read
            // methods (get…) unless --write is given: writes change the real class register.
            let method = args.get(1).context("method")?;
            let write = args.iter().any(|a| a == "--write");
            if !method.starts_with("get") && !write {
                bail!("{method} may write data; pass --write if that is intended (test schools only)");
            }
            let params = match args.get(2).filter(|a| *a != "--write") {
                Some(p) => serde_json::from_str(p)?,
                None => serde_json::json!({}),
            };
            client().await?.intern(method, params).await?
        }
        "get" => {
            client()
                .await?
                .get(&args[1], &query_pairs(&args[2..]))
                .await?
        }
        "bearer" => {
            client()
                .await?
                .get_bearer(&args[1], &query_pairs(&args[2..]))
                .await?
        }
        "topics" => {
            // untis-probe topics <from> <to>   (ISO dates)
            let d = |i: usize| -> Result<NaiveDate> { Ok(args.get(i).context("date")?.parse()?) };
            serde_json::to_value(client().await?.lesson_topics(d(1)?, d(2)?).await?)?
        }
        "relogin-test" => {
            // Kill the server-side session but keep credentials; the next calls must recover.
            let mut u = client().await?;
            let _: Value = u.rpc("logout", serde_json::json!({})).await?;
            let hw =
                Backend::homework(&mut u, Local::now().date_naive(), Local::now().date_naive())
                    .await;
            println!(
                "cookie endpoint after server logout: {}",
                if hw.is_ok() { "recovered" } else { "FAILED" }
            );
            let _: Value = u.rpc("logout", serde_json::json!({})).await?;
            let tg = Backend::timegrid(&mut u).await;
            println!(
                "rpc endpoint after server logout:    {}",
                if tg.is_ok() { "recovered" } else { "FAILED" }
            );
            let _: Value = u.rpc("logout", serde_json::json!({})).await?;
            let ad = Backend::app_data(&mut u).await;
            println!(
                "bearer endpoint after server logout: {}",
                match ad {
                    Ok(_) => "recovered".to_string(),
                    Err(e) => format!("FAILED {e}"),
                }
            );
            return Ok(());
        }
        "check" => {
            let mut c = if args.get(1).is_some_and(|a| a == "demo") {
                if args.get(2).is_some_and(|a| a == "parent") {
                    Client::Demo(Demo::parent(Local::now().date_naive()))
                } else {
                    Client::Demo(Demo::default())
                }
            } else {
                Client::Live(Box::new(client().await?))
            };
            check(&mut c).await;
            return Ok(());
        }
        other => bail!("unknown command {other}"),
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

/// Calls every typed endpoint and reports how many items decoded (or the error).
async fn check(c: &mut Client) {
    let today = Local::now().date_naive();
    let monday = today - Days::new(today.weekday().num_days_from_monday() as u64);
    let sunday = monday + Days::new(6);
    let year_start = NaiveDate::from_ymd_opt(
        if today.month() >= 8 {
            today.year()
        } else {
            today.year() - 1
        },
        8,
        1,
    )
    .unwrap();
    let s = c.session().cloned().unwrap();
    fn report<T>(name: &str, r: untis_core::Result<T>, n: impl Fn(&T) -> String) {
        match r {
            Ok(v) => println!("ok    {name:<16} {}", n(&v)),
            Err(e) => println!("ERROR {name:<16} {e}"),
        }
    }
    report("app_data", c.app_data().await, |a| {
        format!("{} views, {} holidays", a.views().len(), a.holidays.len())
    });
    report("timegrid", c.timegrid().await, |g| {
        format!("{} days", g.len())
    });
    let kind = ElementType::from_id(s.person_type).unwrap_or(ElementType::Student);
    let tt = c.timetable(kind, s.person_id, monday, sunday).await;
    let first = tt
        .as_ref()
        .ok()
        .and_then(|t| t.days.iter().flat_map(|d| &d.grid_entries).next().cloned());
    let my_teacher = first
        .as_ref()
        .and_then(|e| e.elements("TEACHER").first().map(|t| t.short_name.clone()));
    report("timetable", tt, |t| {
        format!(
            "{} days, {} entries",
            t.days.len(),
            t.days.iter().map(|d| d.grid_entries.len()).sum::<usize>()
        )
    });
    if let Some(d) = first.and_then(|e| e.duration) {
        report(
            "lesson_detail",
            c.lesson_detail(kind, s.person_id, d.start, d.end).await,
            |d| {
                format!(
                    "{} entries, content: {:?}",
                    d.calendar_entries.len(),
                    d.calendar_entries
                        .first()
                        .and_then(|e| e.teaching_content.clone())
                        .map(|t| t.chars().count())
                )
            },
        );
    }
    report(
        "class tt",
        c.timetable(ElementType::Class, s.klasse_id, monday, sunday)
            .await,
        |t| {
            format!(
                "{} entries",
                t.days.iter().map(|d| d.grid_entries.len()).sum::<usize>()
            )
        },
    );
    report(
        "homework",
        c.homework(year_start, today + Days::new(30)).await,
        |h| format!("{} homeworks", h.homeworks.len()),
    );
    report(
        "exams",
        c.exams(year_start, today + Days::new(120)).await,
        |e| format!("{} exams", e.len()),
    );
    report("absences", c.absences(year_start, today).await, |a| {
        format!("{} absences", a.absences.len())
    });
    report(
        "classreg_events",
        c.classreg_events(year_start, today).await,
        |e| format!("{} entries", e.len()),
    );
    report(
        "class_services",
        c.class_services(monday, sunday).await,
        |r| format!("{} roles", r.len()),
    );
    report("grades", c.grades(year_start, today).await, |g| {
        format!("{} grades", g.len())
    });
    report("news", c.news(today).await, |n| {
        format!("{} messages", n.messages_of_day.len())
    });
    let inbox = c.inbox().await;
    let first_msg = inbox
        .as_ref()
        .ok()
        .and_then(|i| {
            let m = &i.incoming_messages;
            m.iter().find(|m| m.has_attachments).or(m.first())
        })
        .map(|m| m.id);
    report("inbox", inbox, |i| {
        format!("{} messages", i.incoming_messages.len())
    });

    // --- Batch 2 ---
    let elements = c.timetable_elements().await;
    let teacher = elements.as_ref().ok().and_then(|e| {
        let teachers = || e.iter().filter(|e| e.kind == ElementType::Teacher);
        teachers()
            .find(|t| Some(&t.short_name) == my_teacher.as_ref())
            .or(teachers().next())
            .cloned()
    });
    report("tt_elements", elements, |e| {
        let n = |k| e.iter().filter(|x| x.kind == k).count();
        format!(
            "{} classes (first {:?}), {} teachers, {} rooms, {} students",
            n(ElementType::Class),
            e.iter()
                .find(|x| x.kind == ElementType::Class)
                .map(|x| x.short_name.clone()),
            n(ElementType::Teacher),
            n(ElementType::Room),
            n(ElementType::Student)
        )
    });
    if let Some(t) = teacher {
        report(
            "teacher tt",
            c.timetable(ElementType::Teacher, t.id, monday, sunday)
                .await,
            |t| {
                format!(
                    "{} entries",
                    t.days.iter().map(|d| d.grid_entries.len()).sum::<usize>()
                )
            },
        );
    }
    report("office_hours", c.office_hours(today).await, |h| {
        format!("{} office hours", h.len())
    });
    let msg = c.message(first_msg.unwrap_or(1)).await;
    let msg_attachment = msg
        .as_ref()
        .ok()
        .and_then(|m| m.attachments.first().cloned());
    report("message", msg, |m| {
        format!(
            "{:?}: {} chars, {} attachments",
            m.subject,
            m.body.chars().count(),
            m.attachments.len()
        )
    });

    // Homework given: look back through recent lessons until one has some.
    let lessons: Vec<_> = c
        .timetable(kind, s.person_id, monday - Days::new(14), sunday)
        .await
        .iter()
        .flat_map(|t| &t.days)
        .flat_map(|d| &d.grid_entries)
        .filter_map(|e| e.duration.clone())
        .collect();
    let (mut given, mut checked) = (None, 0);
    for d in lessons.iter().rev().take(40) {
        checked += 1;
        if let Ok(det) = c.lesson_detail(kind, s.person_id, d.start, d.end).await
            && let Some(e) = det
                .calendar_entries
                .iter()
                .find(|e| !e.homeworks_given.is_empty())
        {
            given = Some((d.start, e.homeworks_given.len(), e.homeworks.len()));
            break;
        }
    }
    match given {
        Some((at, g, due)) => println!("ok    {:<16} {at}: {g} given, {due} due", "hw_given"),
        None => println!("ok    {:<16} none in {checked} lessons", "hw_given"),
    }

    let from = today - Days::new(120);
    let t0 = std::time::Instant::now();
    report("lesson_topics", c.lesson_topics(from, today).await, |t| {
        let subjects: std::collections::BTreeSet<&str> =
            t.iter().map(|t| t.subject.as_str()).collect();
        format!(
            "{} topics in 120 days, {} subjects, oldest {:?}, {:.1}s",
            t.len(),
            subjects.len(),
            t.first().map(|t| t.date),
            t0.elapsed().as_secs_f32()
        )
    });

    let hw_attachment = c
        .homework(year_start, today + Days::new(30))
        .await
        .ok()
        .and_then(|h| {
            h.homeworks
                .iter()
                .flat_map(|h| h.attachments.clone())
                .next()
        });
    match hw_attachment.or(msg_attachment) {
        Some(a) => report("download", c.download(&a).await, |b| {
            format!("{:?}: {} bytes ({:?})", a.name, b.len(), a.source)
        }),
        None => println!("ok    {:<16} no attachment to test", "download"),
    }

    let mut day = today;
    while day.weekday().number_from_monday() > 5 {
        day = day + Days::new(1);
    }
    let at = |h, m| day.and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap());
    report(
        "free_rooms",
        c.free_rooms(at(10, 0), at(10, 45)).await,
        |r| format!("{} rooms free {day} 10:00-10:45", r.len()),
    );

    let students = c.students();
    println!("ok    {:<16} {} children", "students", students.len());
    for child in students {
        c.set_active_student(child.id);
        println!("      -- as {} ({})", child.name, child.id);
        let count =
            |t: &untis_core::Timetable| t.days.iter().map(|d| d.grid_entries.len()).sum::<usize>();
        report(
            "  timetable",
            c.timetable(kind, s.person_id, monday, sunday).await,
            |t| format!("{} entries", count(t)),
        );
        report("  homework", c.homework(year_start, today).await, |h| {
            format!("{} homeworks", h.homeworks.len())
        });
        report(
            "  exams",
            c.exams(year_start, today + Days::new(120)).await,
            |e| format!("{} exams", e.len()),
        );
        report("  absences", c.absences(year_start, today).await, |a| {
            format!("{} absences", a.absences.len())
        });
        report("  grades", c.grades(year_start, today).await, |g| {
            format!("{} grades", g.len())
        });
        report("  lesson_topics", c.lesson_topics(from, today).await, |t| {
            format!("{} topics", t.len())
        });
    }
}
