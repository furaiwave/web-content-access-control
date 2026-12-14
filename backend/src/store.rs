//! SQLite schema, seed data and the queries behind the access check.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Result, params, params_from_iter};

use crate::engine::{Action, Mode, Policy, Rule, RuleKind, Target};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS categories (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS rules (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('domain','keyword','url_prefix')),
    pattern TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('allow','block')),
    category_id INTEGER REFERENCES categories(id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 1,
    UNIQUE (kind, pattern, action)
);
CREATE TABLE IF NOT EXISTS client_groups (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    mode TEXT NOT NULL CHECK (mode IN ('blocklist','allowlist')),
    is_default INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS group_categories (
    group_id INTEGER NOT NULL REFERENCES client_groups(id) ON DELETE CASCADE,
    category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    PRIMARY KEY (group_id, category_id)
);
CREATE TABLE IF NOT EXISTS clients (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    ip TEXT NOT NULL UNIQUE,
    group_id INTEGER REFERENCES client_groups(id) ON DELETE SET NULL
);
CREATE TABLE IF NOT EXISTS logs (
    id INTEGER PRIMARY KEY,
    ts INTEGER NOT NULL DEFAULT (unixepoch()),
    client_ip TEXT,
    client_name TEXT,
    group_name TEXT NOT NULL,
    url TEXT NOT NULL,
    host TEXT NOT NULL,
    allowed INTEGER NOT NULL,
    reason TEXT NOT NULL,
    category TEXT
);
CREATE INDEX IF NOT EXISTS logs_ts ON logs(ts);
";

const SEED: &str = "
INSERT INTO categories (id, name) VALUES
    (1, 'Соцмережі'), (2, 'Азартні ігри'), (3, 'Контент 18+'), (4, 'Шкідливі сайти');
INSERT INTO rules (kind, pattern, action, category_id) VALUES
    ('domain', 'facebook.com', 'block', 1),
    ('domain', 'instagram.com', 'block', 1),
    ('domain', 'tiktok.com', 'block', 1),
    ('domain', 'casino.example', 'block', 2),
    ('keyword', 'онлайн-казино', 'block', 2),
    ('domain', 'adult.example', 'block', 3),
    ('domain', 'malware.test', 'block', 4),
    ('domain', 'wikipedia.org', 'allow', NULL);
INSERT INTO client_groups (id, name, mode, is_default) VALUES
    (1, 'За замовчуванням', 'blocklist', 1), (2, 'Діти', 'blocklist', 0);
INSERT INTO group_categories (group_id, category_id) VALUES
    (1, 2), (1, 3), (1, 4), (2, 1), (2, 2), (2, 3), (2, 4);
";

pub fn open(path: &str) -> Result<Connection> {
    if let Some(dir) = Path::new(path)
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
    {
        // A failure here surfaces as an "unable to open" error from SQLite below.
        let _ = std::fs::create_dir_all(dir);
    }
    init(Connection::open(path)?)
}

pub fn init(mut db: Connection) -> Result<Connection> {
    db.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
    let tx = db.transaction()?;
    tx.execute_batch(SCHEMA)?;
    // The default group cannot be deleted, so no groups means a fresh database.
    let empty: bool = tx.query_row("SELECT COUNT(*) = 0 FROM client_groups", [], |r| r.get(0))?;
    if empty {
        tx.execute_batch(SEED)?;
    }
    tx.commit()?;
    Ok(db)
}

pub struct Subject {
    pub client_name: Option<String>,
    pub group_name: String,
    pub policy: Policy,
}

/// Unknown or missing IP addresses fall back to the default group.
pub fn subject(db: &Connection, ip: Option<&str>) -> Result<Subject> {
    let client: Option<(String, Option<i64>)> = db
        .query_row(
            "SELECT name, group_id FROM clients WHERE ip = ?1",
            [ip],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (client_name, group_id) = match client {
        Some((name, group)) => (Some(name), group),
        None => (None, None),
    };
    let (id, group_name, mode): (i64, String, String) = db.query_row(
        "SELECT id, name, mode FROM client_groups WHERE id = ?1 OR is_default = 1
         ORDER BY is_default LIMIT 1",
        [group_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let blocked_categories = db
        .prepare("SELECT category_id FROM group_categories WHERE group_id = ?1")?
        .query_map([id], |r| r.get(0))?
        .collect::<Result<HashSet<i64>>>()?;
    Ok(Subject {
        client_name,
        group_name,
        policy: Policy {
            mode: Mode::from_db(&mode),
            blocked_categories,
        },
    })
}

/// Domain rules are looked up by the host and its parents (covered by the
/// UNIQUE index), so large blocklists stay cheap; other rules are scanned.
pub fn candidate_rules(db: &Connection, target: &Target) -> Result<Vec<Rule>> {
    let host = target.host.as_str();
    let mut suffixes = vec![host];
    suffixes.extend(host.match_indices('.').map(|(i, _)| &host[i + 1..]));
    let marks = vec!["?"; suffixes.len()].join(",");
    let columns = "SELECT id, kind, pattern, action, category_id FROM rules WHERE enabled = 1";
    let sql = format!(
        "{columns} AND kind = 'domain' AND pattern IN ({marks})
         UNION ALL {columns} AND kind IN ('keyword', 'url_prefix')
         ORDER BY 1"
    );
    db.prepare(&sql)?
        .query_map(params_from_iter(suffixes), |r| {
            Ok(Rule {
                id: r.get(0)?,
                kind: RuleKind::from_db(&r.get::<_, String>(1)?),
                pattern: r.get(2)?,
                action: Action::from_db(&r.get::<_, String>(3)?),
                category_id: r.get(4)?,
            })
        })?
        .collect()
}

pub fn category_name(db: &Connection, id: i64) -> Result<Option<String>> {
    db.query_row("SELECT name FROM categories WHERE id = ?1", [id], |r| {
        r.get(0)
    })
    .optional()
}

pub fn purge_logs(db: &Connection, retention_days: u32) -> Result<usize> {
    db.execute(
        "DELETE FROM logs WHERE ts < unixepoch() - ?1",
        params![i64::from(retention_days) * 86_400],
    )
}
