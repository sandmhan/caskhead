//! Strict, confirmed owner commands for collectible sets. Routing and persistence live elsewhere.
use super::entry;
use crate::domain::{BottleId, valid_text};
use axum::http::StatusCode;
use serde::Deserialize;

const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

#[derive(Deserialize)]
pub(super) struct Edit {
    pub(super) csrf: String,
    confirm: bool,
    set: String,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Create {
        name: String,
        labels: Vec<String>,
    },
    Link {
        revision: String,
        position: u32,
        bottle: String,
        bottle_revision: String,
        release_revision: String,
    },
    Unlink {
        revision: String,
        position: u32,
    },
}

pub(super) enum Command {
    Create {
        name: String,
        labels: Vec<String>,
    },
    Link {
        revision: i64,
        position: u32,
        bottle: BottleId,
        bottle_revision: i64,
        release_revision: i64,
    },
    Unlink {
        revision: i64,
        position: u32,
    },
}

pub(super) fn lower_id(value: &str) -> Result<[u8; 16], StatusCode> {
    if value.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(INVALID);
    }
    entry::identifier(value)
}

fn position(value: u32) -> Result<u32, StatusCode> {
    if (1..=128).contains(&value) {
        Ok(value)
    } else {
        Err(INVALID)
    }
}

impl Edit {
    pub(super) fn validate(self) -> Result<([u8; 16], Command), StatusCode> {
        if !self.confirm {
            return Err(INVALID);
        }
        let id = lower_id(&self.set)?;
        let command = match self.action {
            Action::Create { name, labels } => {
                entry::uuid(&self.set)?;
                if !valid_text(&name, 512)
                    || !(1..=128).contains(&labels.len())
                    || labels.iter().any(|label| !valid_text(label, 512))
                {
                    return Err(INVALID);
                }
                Command::Create { name, labels }
            }
            Action::Link {
                revision,
                position: slot,
                bottle,
                bottle_revision,
                release_revision,
            } => Command::Link {
                revision: entry::version(&revision)?,
                position: position(slot)?,
                bottle: BottleId(lower_id(&bottle)?),
                bottle_revision: entry::version(&bottle_revision)?,
                release_revision: entry::version(&release_revision)?,
            },
            Action::Unlink {
                revision,
                position: slot,
            } => Command::Unlink {
                revision: entry::version(&revision)?,
                position: position(slot)?,
            },
        };
        Ok((id, command))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "00112233445546778899aabbccddeeff";
    const BOTTLE: &str = "000102030405060708090a0b0c0d0e0f";

    fn payload(fields: &str) -> String {
        format!(r#"{{"csrf":"token","confirm":true,"set":"{ID}",{fields}}}"#)
    }

    fn validate(body: &str) -> Result<([u8; 16], Command), StatusCode> {
        serde_json::from_str::<Edit>(body)
            .map_err(|_| StatusCode::BAD_REQUEST)?
            .validate()
    }

    #[test]
    fn accepts_commands_and_preserves_labels_and_revisions() {
        let (_, command) = validate(&payload(
            r#""action":"create","name":" Set ","labels":[" one\n", " one\n"]"#,
        ))
        .unwrap();
        assert!(
            matches!(command, Command::Create { name, labels } if name == " Set " && labels == [" one\n", " one\n"])
        );
        let (_, command) = validate(&payload(&format!(r#""action":"link","revision":"9007199254740993","position":128,"bottle":"{BOTTLE}","bottle_revision":"9223372036854775807","release_revision":"2""#))).unwrap();
        assert!(
            matches!(command, Command::Link { revision: 9_007_199_254_740_993, position: 128, bottle, bottle_revision: i64::MAX, release_revision: 2 } if bottle.0 == [0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15])
        );
        let (_, command) =
            validate(&payload(r#""action":"unlink","revision":"1","position":1"#)).unwrap();
        assert!(matches!(
            command,
            Command::Unlink {
                revision: 1,
                position: 1
            }
        ));
    }

    #[test]
    fn rejects_wrong_shape_duplicate_unknown_and_mixed_fields() {
        for fields in [
            r#""action":"create","name":"A""#,
            r#""action":"create","name":"A","labels":["x"],"position":1"#,
            r#""action":"create","name":"A","labels":[null]"#,
            r#""action":"create","name":"A","labels":["x"],"name":"B""#,
            r#""action":"unlink","revision":1,"position":1"#,
            r#""action":"unlink","revision":"1","position":"1""#,
            r#""action":"unlink","revision":"1","position":1.0"#,
            r#""action":"unlink","revision":"1","position":1,"csrf":"other""#,
            r#""action":"unlink","revision":"1","position":1,"action":"link""#,
            r#""action":"unlink","revision":"1","position":1,"bottle":null"#,
            r#""action":"link","revision":"1","position":1,"bottle":"00","bottle_revision":"1""#,
            r#""action":"unknown""#,
        ] {
            let body = payload(fields);
            assert!(
                matches!(validate(&body), Err(StatusCode::BAD_REQUEST)),
                "{body}"
            );
        }
    }

    #[test]
    fn rejects_invalid_text_bounds_ids_confirmation_and_revisions() {
        let create = payload(r#""action":"create","name":"A","labels":["x"]"#);
        for body in [
            create.replace("true", "false"),
            create.replace(ID, &ID.to_uppercase()),
            create.replace(ID, "00112233445516778899aabbccddeeff"),
            create.replace(ID, "00"),
            create.replace(r#""name":"A""#, r#""name":"  ""#),
            create.replace(r#""name":"A""#, &format!(r#""name":"{}""#, "a".repeat(513))),
            create.replace(r#"["x"]"#, "[]"),
            create.replace(r#"["x"]"#, &format!("[{}]", vec![r#""x""#; 129].join(","))),
            create.replace(r#"["x"]"#, r#"["\u0000"]"#),
            create.replace(r#"["x"]"#, &format!(r#"["{}"]"#, "é".repeat(257))),
        ] {
            assert!(matches!(validate(&body), Err(INVALID)), "{body}");
        }
        let link = payload(&format!(
            r#""action":"link","revision":"1","position":1,"bottle":"{BOTTLE}","bottle_revision":"2","release_revision":"3""#
        ));
        for body in [
            link.replace(BOTTLE, &BOTTLE.to_uppercase()),
            link.replace(BOTTLE, "xx"),
            link.replace(r#""revision":"1""#, r#""revision":"01""#),
            link.replace(r#""bottle_revision":"2""#, r#""bottle_revision":"0""#),
            link.replace(
                r#""release_revision":"3""#,
                r#""release_revision":"9223372036854775808""#,
            ),
            link.replace(r#""position":1"#, r#""position":0"#),
            link.replace(r#""position":1"#, r#""position":129"#),
        ] {
            assert!(matches!(validate(&body), Err(INVALID)), "{body}");
        }
    }
}
