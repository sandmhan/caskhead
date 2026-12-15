//! Confirmed owner-only creation and changes to an infinity bottle.
use super::{Reply, Shared, entry};
use crate::{
    application::infinity::{self, Change, Error},
    domain::{BottleId, infinity::InfinityId},
};
use axum::{
    Extension,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use serde::Deserialize;
use sqlx::SqlitePool;

pub(super) const PATH: &str = "/owner/infinity";
pub(super) const BODY_LIMIT: usize = 8192;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

#[derive(Deserialize)]
struct Edit {
    csrf: String,
    confirm: bool,
    infinity: String,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Create {
        name: String,
        capacity_ml: u32,
    },
    Add {
        revision: String,
        source: String,
        bottle_revision: String,
        release_revision: String,
        volume_ml: u32,
    },
    Withdraw {
        revision: String,
        volume_ml: u32,
    },
}

enum Command {
    Create {
        name: String,
        capacity_ml: u32,
    },
    Add {
        revision: i64,
        source: BottleId,
        bottle_revision: i64,
        release_revision: i64,
        volume_ml: u32,
    },
    Withdraw {
        revision: i64,
        volume_ml: u32,
    },
}

pub(super) fn lower_id(value: &str) -> Result<[u8; 16], StatusCode> {
    if value.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(INVALID);
    }
    entry::identifier(value)
}

impl Edit {
    fn validate(self) -> Result<(InfinityId, Command), StatusCode> {
        if !self.confirm {
            return Err(INVALID);
        }
        let bytes = lower_id(&self.infinity)?;
        let command = match self.action {
            Action::Create { name, capacity_ml } => {
                entry::uuid(&self.infinity)?;
                Command::Create { name, capacity_ml }
            }
            Action::Add {
                revision,
                source,
                bottle_revision,
                release_revision,
                volume_ml,
            } => Command::Add {
                revision: entry::version(&revision)?,
                source: BottleId(lower_id(&source)?),
                bottle_revision: entry::version(&bottle_revision)?,
                release_revision: entry::version(&release_revision)?,
                volume_ml,
            },
            Action::Withdraw {
                revision,
                volume_ml,
            } => Command::Withdraw {
                revision: entry::version(&revision)?,
                volume_ml,
            },
        };
        Ok((InfinityId(bytes), command))
    }
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    let (id, command) = edit.validate()?;
    let status = match command {
        Command::Create { name, capacity_ml } => {
            infinity::create(&pool, id, &name, capacity_ml)
                .await
                .map_err(save_error)?;
            StatusCode::CREATED
        }
        Command::Add {
            revision,
            source,
            bottle_revision,
            release_revision,
            volume_ml,
        } => {
            infinity::change(
                &pool,
                id,
                revision,
                Change::Add {
                    source,
                    bottle_revision,
                    release_revision,
                    volume_ml,
                },
            )
            .await
            .map_err(save_error)?;
            StatusCode::NO_CONTENT
        }
        Command::Withdraw {
            revision,
            volume_ml,
        } => {
            infinity::change(&pool, id, revision, Change::Withdraw { volume_ml })
                .await
                .map_err(save_error)?;
            StatusCode::NO_CONTENT
        }
    };
    Ok(status.into_response())
}

fn save_error(error: Error) -> StatusCode {
    match error {
        Error::Inventory(error) => entry::save_error(error),
        Error::Blend(_) => INVALID,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "00112233445546778899aabbccddeeff";
    const SOURCE: &str = "000102030405060708090a0b0c0d0e0f";

    fn payload(fields: &str) -> String {
        format!(r#"{{"csrf":"token","confirm":true,"infinity":"{ID}",{fields}}}"#)
    }

    fn validate(body: &str) -> Result<(InfinityId, Command), StatusCode> {
        serde_json::from_str::<Edit>(body)
            .map_err(|_| StatusCode::BAD_REQUEST)?
            .validate()
    }

    #[test]
    fn maps_application_errors_to_safe_statuses() {
        use crate::{application::InventoryError, domain::infinity::InfinityError};
        assert_eq!(
            save_error(Error::Inventory(InventoryError::Conflict)),
            StatusCode::CONFLICT
        );
        assert_eq!(
            save_error(Error::Inventory(InventoryError::Missing)),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            save_error(Error::Inventory(InventoryError::PhotoStorage)),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(save_error(Error::Blend(InfinityError::ZeroVolume)), INVALID);
    }

    #[test]
    fn accepts_each_action_and_preserves_full_precision_revisions() {
        let (_, command) = validate(&payload(
            r#""action":"create","name":"Blend","capacity_ml":1000"#,
        ))
        .unwrap();
        assert!(matches!(command, Command::Create { name, capacity_ml: 1000 } if name == "Blend"));
        let body = payload(&format!(
            r#""action":"add","revision":"9007199254740993","source":"{SOURCE}","bottle_revision":"9223372036854775807","release_revision":"2","volume_ml":50"#
        ));
        let (_, command) = validate(&body).unwrap();
        assert!(
            matches!(command, Command::Add { revision: 9_007_199_254_740_993, source, bottle_revision: i64::MAX, release_revision: 2, volume_ml: 50 } if source.0 == [0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15])
        );
        let (_, command) = validate(&payload(
            r#""action":"withdraw","revision":"1","volume_ml":25"#,
        ))
        .unwrap();
        assert!(matches!(
            command,
            Command::Withdraw {
                revision: 1,
                volume_ml: 25
            }
        ));
    }

    #[test]
    fn rejects_duplicate_missing_extra_and_wrong_types() {
        for fields in [
            r#""action":"create","capacity_ml":100"#,
            r#""action":"create","name":"A","capacity_ml":100,"revision":"1""#,
            r#""action":"create","name":"A","capacity_ml":null"#,
            r#""action":"create","name":"A","capacity_ml":-1"#,
            r#""action":"create","name":"A","capacity_ml":4294967296"#,
            r#""action":"withdraw","revision":1,"volume_ml":1"#,
            r#""action":"withdraw","revision":"1","volume_ml":1.0"#,
            r#""action":"withdraw","revision":"1","volume_ml":1,"source":null"#,
            r#""action":"withdraw","revision":"1","volume_ml":1,"volume_ml":2"#,
            r#""action":"withdraw","revision":"1","volume_ml":1,"csrf":"other""#,
            r#""action":"withdraw","revision":"1","volume_ml":1,"action":"add""#,
            r#""action":"add","revision":"1","source":"00","bottle_revision":"1","volume_ml":1"#,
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
    fn rejects_unconfirmed_noncanonical_ids_and_revisions() {
        let create = payload(r#""action":"create","name":"A","capacity_ml":100"#);
        for body in [
            create.replace("true", "false"),
            create.replace(ID, &ID.to_uppercase()),
            create.replace(ID, "00112233445516778899aabbccddeeff"),
            create.replace(ID, "00"),
        ] {
            assert!(matches!(validate(&body), Err(INVALID)), "{body}");
        }
        let add = payload(&format!(
            r#""action":"add","revision":"1","source":"{SOURCE}","bottle_revision":"2","release_revision":"3","volume_ml":10"#
        ));
        for body in [
            add.replace(SOURCE, &SOURCE.to_uppercase()),
            add.replace(SOURCE, "xx"),
            add.replace(r#""revision":"1""#, r#""revision":"01""#),
            add.replace(r#""bottle_revision":"2""#, r#""bottle_revision":"0""#),
            add.replace(
                r#""release_revision":"3""#,
                r#""release_revision":"9223372036854775808""#,
            ),
        ] {
            assert!(matches!(validate(&body), Err(INVALID)), "{body}");
        }
    }
}
