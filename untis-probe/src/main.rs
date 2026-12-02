//! Developer CLI for exploring WebUntis endpoints with the credentials in `.env`.
//!
//! ```text
//! untis-probe schools <query>
//! untis-probe login
//! untis-probe rpc <method> [json-params]
//! untis-probe get <path> [key=value ...]       # cookie session
//! untis-probe bearer <path> [key=value ...]    # JWT bearer
//! untis-probe check [demo]                      # run every typed view
//! ```

use anyhow::{Context, Result, bail};
use chrono::{Datelike, Days, Local, NaiveDate};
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
        bail!("usage: untis-probe <schools|login|rpc|get|bearer> ...");
    };
    let out: Value = match cmd.as_str() {
        "schools" => serde_json::to_value(untis_core::search_schools(&args[1..].join(" ")).await?)?,
        "login" => serde_json::to_value(client().await?.session())?,
        "rpc" => {
            let params = match args.get(2) {
                Some(p) => serde_json::from_str(p)?,
                None => serde_json::json!({}),
            };
            client().await?.rpc(&args[1], params).await?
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
                Client::Demo(Demo::default())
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
    report("inbox", c.inbox().await, |i| {
        format!("{} messages", i.incoming_messages.len())
    });
}
