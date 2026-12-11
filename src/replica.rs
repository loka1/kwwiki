//! Read the competition window from a Wikimedia Wiki Replica.
//!
//! The web process never connects to MySQL: only the refresh job does. The
//! connection comes from `TOOL_REPLICA_USER`/`TOOL_REPLICA_PASSWORD` (the
//! build-service container gets them) or `~/replica.my.cnf` on the bastion.

use mysql::prelude::*;
use mysql::{OptsBuilder, Params, Pool, Value};
use std::collections::HashMap;
use std::time::Duration;

use crate::model::Event;
use crate::time;

pub type ReplicaResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const DEFAULT_HOST: &str = "arwiki.analytics.db.svc.wikimedia.cloud";
const DEFAULT_DB: &str = "arwiki_p";

#[derive(Clone)]
pub struct Replica {
    pool: Pool,
}

impl Replica {
    pub fn connect() -> ReplicaResult<Self> {
        let (user, password) = credentials()?;
        let host = std::env::var("REPLICA_HOST").unwrap_or_else(|_| DEFAULT_HOST.into());
        let db = std::env::var("REPLICA_DB").unwrap_or_else(|_| DEFAULT_DB.into());
        let port: u16 = std::env::var("REPLICA_PORT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(3306);
        let opts = OptsBuilder::new()
            .ip_or_hostname(Some(host))
            .tcp_port(port)
            .user(Some(user))
            .pass(Some(password))
            .db_name(Some(db))
            .tcp_connect_timeout(Some(Duration::from_secs(10)));
        Ok(Self {
            pool: Pool::new(opts)?,
        })
    }

    /// Revision rows by participants in namespace 0 for `[start, end)`.
    /// `start`/`end` use the replica's `YYYYMMDDHHMMSS` format.
    pub fn events(&self, names: &[String], start: &str, end: &str) -> ReplicaResult<Vec<Event>> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let mut conn = self.pool.get_conn()?;
        let _ = conn.query_drop("SET max_statement_time = 120");
        let placeholders = vec!["?"; names.len()].join(",");
        let sql = format!(
            "SELECT r.rev_id, a.actor_name, r.rev_timestamp, r.rev_page, r.rev_parent_id,
                    r.rev_len, COALESCE(prev.rev_len, 0), p.page_title, r.rev_minor_edit
             FROM revision r
             JOIN actor a ON a.actor_id = r.rev_actor
             JOIN page p ON p.page_id = r.rev_page
             LEFT JOIN revision prev ON prev.rev_id = r.rev_parent_id
             WHERE a.actor_name IN ({placeholders})
               AND r.rev_timestamp >= ? AND r.rev_timestamp < ?
               AND p.page_namespace = 0
             ORDER BY r.rev_timestamp, r.rev_id"
        );
        let mut params: Vec<Value> = names.iter().map(|name| Value::from(name.clone())).collect();
        params.push(Value::from(start.to_string()));
        params.push(Value::from(end.to_string()));

        let rows: Vec<mysql::Row> = conn.exec(&sql, Params::Positional(params))?;
        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            let rev_id: u64 = row.get(0).unwrap_or(0);
            let user = decode(row.get::<Vec<u8>, _>(1));
            let ts_raw = decode(row.get::<Vec<u8>, _>(2));
            let Some(ts) = time::parse_timestamp(&ts_raw) else {
                continue;
            };
            let page_id: u64 = row.get(3).unwrap_or(0);
            let parent_id: u64 = row.get(4).unwrap_or(0);
            let size: i64 = row.get(5).unwrap_or(0);
            let prev_size: i64 = row.get(6).unwrap_or(0);
            let title = decode(row.get::<Vec<u8>, _>(7)).replace('_', " ");
            let minor: i64 = row.get::<i64, _>(8).unwrap_or(0);
            events.push(Event {
                rev_id: rev_id as i64,
                user,
                ts,
                page_id: page_id as i64,
                title,
                parent_id: parent_id as i64,
                size,
                prev_size,
                delta: size - prev_size,
                creation: parent_id == 0,
                minor: minor != 0,
            });
        }
        Ok(events)
    }
}

fn decode(value: Option<Vec<u8>>) -> String {
    String::from_utf8_lossy(&value.unwrap_or_default()).into_owned()
}

fn credentials() -> ReplicaResult<(String, String)> {
    let user = std::env::var("TOOL_REPLICA_USER")
        .or_else(|_| std::env::var("REPLICA_USER"))
        .ok();
    let password = std::env::var("TOOL_REPLICA_PASSWORD")
        .or_else(|_| std::env::var("REPLICA_PASSWORD"))
        .ok();
    if let (Some(user), Some(password)) = (user.clone(), password.clone()) {
        return Ok((user, password));
    }

    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let path = std::path::Path::new(&home).join("replica.my.cnf");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        format!(
            "no replica credentials: set TOOL_REPLICA_USER/TOOL_REPLICA_PASSWORD or provide {} ({error})",
            path.display()
        )
    })?;
    let parsed = parse_my_cnf(&text);
    Ok((
        user.or_else(|| parsed.get("user").cloned())
            .ok_or("replica.my.cnf has no user")?,
        password
            .or_else(|| parsed.get("password").cloned())
            .ok_or("replica.my.cnf has no password")?,
    ))
}

fn parse_my_cnf(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';', '[']) {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            out.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_my_cnf() {
        let parsed =
            parse_my_cnf("[client]\nuser=s12345\npassword=secret\n# comment\nhost=example\n");
        assert_eq!(parsed.get("user").map(String::as_str), Some("s12345"));
        assert_eq!(parsed.get("password").map(String::as_str), Some("secret"));
    }
}
