//! Developer CLI for exploring WebUntis endpoints with the credentials in `.env`.
//!
//! ```text
//! untis-probe schools <query>
//! untis-probe login
//! untis-probe rpc <method> [json-params]
//! untis-probe get <path> [key=value ...]       # cookie session
//! untis-probe bearer <path> [key=value ...]    # JWT bearer
//! ```

use anyhow::{Context, Result, bail};
use serde_json::Value;
use untis_core::Untis;

fn env(key: &str) -> Result<String> {
    std::env::var(key).with_context(|| format!("{key} missing from .env"))
}

fn query_pairs(args: &[String]) -> Vec<(String, String)> {
    args.iter()
        .filter_map(|a| a.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
        .collect()
}

async fn client() -> Result<Untis> {
    let mut untis = Untis::new(&env("UNTIS_SERVER")?, &env("UNTIS_SCHOOL")?)?;
    untis.login(&env("UNTIS_USER")?, &env("UNTIS_PASS")?).await?;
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
        "get" => client().await?.get(&args[1], &query_pairs(&args[2..])).await?,
        "bearer" => client().await?.get_bearer(&args[1], &query_pairs(&args[2..])).await?,
        other => bail!("unknown command {other}"),
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
