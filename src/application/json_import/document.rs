//! Keep input borrowed and decode one flat record at a time, not a second
//! collection-sized tree. serde_json validates the complete document first.
use super::{JsonImportError::Invalid, Result};
use crate::{
    application::csv_row::uuid, domain::valid_date, storage::json_projections::decimal_string,
};
use serde::de::{Deserialize, Deserializer, Error, MapAccess, Visitor};
use serde_json::value::RawValue;
use sqlx::SqliteConnection;
use std::collections::BTreeMap;

struct Object<'a>(BTreeMap<String, &'a RawValue>);

impl<'de> Deserialize<'de> for Object<'de> {
    fn deserialize<D: Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
        struct Members;
        impl<'de> Visitor<'de> for Members {
            type Value = Object<'de>;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object with distinct fields")
            }

            fn visit_map<M: MapAccess<'de>>(
                self,
                mut map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                let mut values = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    // The entities object is the widest object in version 1.
                    if values.len() >= 19
                        || key.len() > 32
                        || values.insert(key, map.next_value()?).is_some()
                    {
                        return Err(M::Error::custom("unexpected or repeated field"));
                    }
                }
                Ok(Object(values))
            }
        }
        de.deserialize_map(Members)
    }
}

pub(super) struct Document<'a>(Object<'a>);

impl<'a> Document<'a> {
    pub(super) fn parse(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() > 64 * 1024 * 1024 {
            return Err(Invalid);
        }
        let Object(mut fields) = serde_json::from_slice(bytes)?;
        let exported: String =
            serde_json::from_str(fields.remove("exported_at").ok_or(Invalid)?.get())?;
        if !timestamp(&exported, true)
            || fields.remove("schema_version").ok_or(Invalid)?.get() != "1"
            || fields.len() != 1
        {
            return Err(Invalid);
        }
        let entities = fields.remove("entities").ok_or(Invalid)?;
        Ok(Self(serde_json::from_str(entities.get())?))
    }

    pub(super) fn finish(self) -> Result<()> {
        if self.0.0.is_empty() {
            Ok(())
        } else {
            Err(Invalid)
        }
    }

    pub(super) async fn rows(
        &mut self,
        db: &mut SqliteConnection,
        table: &'static str,
    ) -> Result<Rows<'a>> {
        let array = self.0.0.remove(table).ok_or(Invalid)?.get();
        let rest = array
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .ok_or(Invalid)?;
        // The caller has verified the exact schema under the writer lock. The
        // projection tests pin every column and its order to version 1.
        let columns: Vec<(String, String, i64)> =
            sqlx::query_as("SELECT name, type, pk FROM pragma_table_info(?, 'main') ORDER BY cid")
                .bind(table)
                .fetch_all(db)
                .await?;
        Ok(Rows {
            table,
            columns,
            rest: rest.trim_start(),
            previous: Vec::new(),
        })
    }
}

fn timestamp(s: &str, envelope: bool) -> bool {
    let Some(s) = (if envelope {
        s.strip_suffix('Z')
    } else {
        Some(s)
    }) else {
        return false;
    };
    if s.len() != 19
        || !s.is_ascii()
        || !valid_date(&s[..10])
        || s.as_bytes()[10] != if envelope { b'T' } else { b' ' }
    {
        return false;
    }
    let time = &s[11..];
    time.bytes().enumerate().all(|(i, b)| {
        if i == 2 || i == 5 {
            b == b':'
        } else {
            b.is_ascii_digit()
        }
    }) && &time[..2] < "24"
        && &time[3..5] < "60"
        && &time[6..] < "60"
}

#[derive(Clone, PartialOrd, Ord, PartialEq, Eq)]
pub(super) enum Cell {
    Null,
    Id([u8; 16]),
    Number(i64),
    Text(String),
}

fn cell(table: &str, name: &str, kind: &str, raw: &str) -> Result<Cell> {
    if raw == "null" {
        return Ok(Cell::Null); // SQLite enforces NOT NULL, including composite keys.
    }
    match kind {
        "BLOB" => Ok(Cell::Id(
            uuid(&serde_json::from_str::<String>(raw)?).ok_or(Invalid)?,
        )),
        "INTEGER" if decimal_string(table, name) => {
            let value: String = serde_json::from_str(raw)?;
            let n: i64 = value.parse().map_err(|_| Invalid)?;
            if n.to_string() != value {
                return Err(Invalid);
            }
            Ok(Cell::Number(n))
        }
        "INTEGER" => Ok(Cell::Number(serde_json::from_str(raw)?)),
        "TEXT" => {
            let value: String = serde_json::from_str(raw)?;
            if value.contains('\0') || (name.ends_with("_at") && !timestamp(&value, false)) {
                return Err(Invalid);
            }
            Ok(Cell::Text(value))
        }
        _ => Err(Invalid),
    }
}

pub(super) type Record = BTreeMap<String, Cell>;

pub(super) struct Rows<'a> {
    pub(super) table: &'static str,
    pub(super) columns: Vec<(String, String, i64)>,
    rest: &'a str,
    previous: Vec<Cell>,
}

impl Rows<'_> {
    pub(super) fn next(&mut self) -> Result<Option<Record>> {
        if self.rest.is_empty() {
            return Ok(None);
        }
        // The outer RawValue already checked brackets and separators. Advance
        // by the actual JSON parser's offset, never by splitting string values.
        let mut stream = serde_json::Deserializer::from_str(self.rest).into_iter::<Object<'_>>();
        let Object(mut fields) = stream.next().ok_or(Invalid)??;
        self.rest = self.rest[stream.byte_offset()..].trim_start();
        if !self.rest.is_empty() {
            self.rest = self.rest.strip_prefix(',').ok_or(Invalid)?.trim_start();
        }
        if fields.len() != self.columns.len() {
            return Err(Invalid);
        }
        let mut row = Record::new();
        let mut key = Vec::new();
        for (name, kind, pk) in &self.columns {
            let raw = fields.remove(name).ok_or(Invalid)?;
            let value = cell(self.table, name, kind, raw.get())?;
            if *pk > 0 {
                key.push((*pk, value.clone()));
            }
            row.insert(name.clone(), value);
        }
        key.sort_unstable();
        let key: Vec<_> = key.into_iter().map(|(_, value)| value).collect();
        if key <= self.previous {
            return Err(Invalid);
        }
        self.previous = key;
        Ok(Some(row))
    }
}
