//! Native owner controls for the shared, in-memory phone session slot.
use super::{Reply, Shared, authenticate};
use crate::application::phone_credentials::PhoneSessions;
use axum::{
    Extension,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use constant_time_eq::constant_time_eq;
use std::{sync::Arc, time::Instant};
use tokio::sync::Mutex;

/// Set `DefaultBodyLimit::max(FORM_LIMIT)` on both native owner POST routes.
pub(super) const FORM_LIMIT: usize = 128;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("pair.js"),
    )
}

enum Action {
    Challenge,
    Revoke,
}

/// Issue a PIN for display to the owner only. Mount behind the native owner guard.
pub(super) async fn challenge(
    State(state): State<Shared>,
    Extension(sessions): Extension<Arc<Mutex<PhoneSessions>>>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    act(state, sessions, headers, body, Action::Challenge).await
}

/// Cancel any pending PIN and revoke the active phone. Mount behind the native owner guard.
pub(super) async fn revoke(
    State(state): State<Shared>,
    Extension(sessions): Extension<Arc<Mutex<PhoneSessions>>>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    act(state, sessions, headers, body, Action::Revoke).await
}

async fn act(
    state: Shared,
    sessions: Arc<Mutex<PhoneSessions>>,
    headers: HeaderMap,
    body: Bytes,
    action: Action,
) -> Reply {
    if body.len() > FORM_LIMIT {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let mut sessions = sessions.lock().await;
    // Authorize only after waiting and hold both locks through the mutation so
    // that logout cannot race between the authorization and the action.
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, &headers, now)?;
    let confirm = match action {
        Action::Challenge => "pair",
        Action::Revoke => "revoke",
    };
    let expected = format!("csrf={}&confirm={confirm}", owner.csrf);
    if !constant_time_eq(&body, expected.as_bytes()) {
        return Err(StatusCode::FORBIDDEN);
    }
    let response = match action {
        Action::Challenge => {
            let pin = sessions
                .challenge()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            (
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                Bytes::copy_from_slice(pin.digits()),
            )
                .into_response()
        }
        Action::Revoke => {
            sessions.revoke();
            StatusCode::NO_CONTENT.into_response()
        }
    };
    owner.last = now;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::{FORM_LIMIT, challenge, revoke};
    use crate::{
        application::phone_credentials::{PhoneAccess, PhoneSessions},
        web::owner::{Access, COOKIE, IDLE, Session, Shared},
    };
    use axum::{
        Extension,
        body::{Bytes, to_bytes},
        extract::State,
        http::{HeaderMap, StatusCode, header},
    };
    use std::{future::poll_fn, sync::Arc, task::Poll, time::Instant};
    use tokio::sync::Mutex;

    const CSRF: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const OWNER_TOKEN: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn owner() -> (Shared, HeaderMap) {
        let now = Instant::now();
        let state = Arc::new(std::sync::Mutex::new(Access::Active(Session {
            session: OWNER_TOKEN.into(),
            csrf: CSRF.into(),
            start: now,
            last: now,
            filters: Default::default(),
            filter_version: 0,
            preview: None,
        })));
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            format!("{COOKIE}={OWNER_TOKEN}").parse().unwrap(),
        );
        (state, headers)
    }

    fn confirmed(action: &str) -> Bytes {
        format!("csrf={CSRF}&confirm={action}").into()
    }

    #[tokio::test]
    async fn challenge_delivers_only_digits_and_revoke_clears_both_phone_and_pending_pin() {
        let (state, headers) = owner();
        let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
        let issue = || {
            challenge(
                State(state.clone()),
                Extension(sessions.clone()),
                headers.clone(),
                confirmed("pair"),
            )
        };
        let first = issue().await.unwrap();
        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(
            first.headers()[header::CONTENT_TYPE],
            "text/plain; charset=utf-8"
        );
        assert!(!first.headers().contains_key(header::SET_COOKIE));
        let body = to_bytes(first.into_body(), 8).await.unwrap();
        assert_eq!(body.len(), 8);
        assert!(body.iter().all(u8::is_ascii_digit));
        let peer = "192.0.2.1".parse().unwrap();
        let phone = sessions.lock().await.redeem(peer, &body).unwrap();

        let pending = to_bytes(issue().await.unwrap().into_body(), 8)
            .await
            .unwrap();
        assert!(
            sessions
                .lock()
                .await
                .check(phone.token(), PhoneAccess::Read)
        );
        for _ in 0..2 {
            let response = revoke(
                State(state.clone()),
                Extension(sessions.clone()),
                headers.clone(),
                confirmed("revoke"),
            )
            .await
            .unwrap();
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
            assert!(to_bytes(response.into_body(), 0).await.unwrap().is_empty());
        }
        let mut sessions = sessions.lock().await;
        assert!(!sessions.check(phone.token(), PhoneAccess::Read));
        assert!(sessions.redeem(peer, &pending).is_none());
    }

    #[tokio::test]
    async fn both_actions_require_owner_cookie_csrf_and_exact_confirmation() {
        let (state, headers) = owner();
        let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
        let pin = sessions.lock().await.challenge().unwrap();
        let mut phone_headers = HeaderMap::new();
        phone_headers.insert(
            header::COOKIE,
            format!("caskhead_phone={OWNER_TOKEN}").parse().unwrap(),
        );
        for action in ["pair", "revoke"] {
            let submit = |headers, body| async {
                let state = State(state.clone());
                let sessions = Extension(sessions.clone());
                if action == "pair" {
                    challenge(state, sessions, headers, body).await
                } else {
                    revoke(state, sessions, headers, body).await
                }
            };
            assert!(matches!(
                submit(phone_headers.clone(), confirmed(action)).await,
                Err(StatusCode::UNAUTHORIZED)
            ));
            assert!(matches!(
                submit(headers.clone(), vec![b'a'; FORM_LIMIT + 1].into()).await,
                Err(StatusCode::PAYLOAD_TOO_LARGE)
            ));
            for body in [
                format!("csrf={OWNER_TOKEN}&confirm={action}"),
                format!("csrf={CSRF}"),
                format!("csrf={CSRF}&confirm="),
                format!("csrf={CSRF}&confirm={action}&confirm={action}"),
                format!(
                    "csrf={CSRF}&confirm={}",
                    if action == "pair" { "revoke" } else { "pair" }
                ),
            ] {
                assert!(matches!(
                    submit(headers.clone(), body.into()).await,
                    Err(StatusCode::FORBIDDEN)
                ));
            }
        }
        let peer = "192.0.2.1".parse().unwrap();
        assert!(sessions.lock().await.redeem(peer, pin.digits()).is_some());
    }

    #[tokio::test]
    async fn both_actions_recheck_owner_after_waiting_for_phone_lock() {
        for action in ["pair", "revoke"] {
            for sign_out in [true, false] {
                let (state, headers) = owner();
                let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
                let mut held = sessions.lock().await;
                let pin = held.challenge().unwrap();
                let mut waiting = Box::pin(async {
                    let args = (
                        State(state.clone()),
                        Extension(sessions.clone()),
                        headers,
                        confirmed(action),
                    );
                    if action == "pair" {
                        challenge(args.0, args.1, args.2, args.3).await
                    } else {
                        revoke(args.0, args.1, args.2, args.3).await
                    }
                });
                poll_fn(|cx| {
                    assert!(waiting.as_mut().poll(cx).is_pending());
                    Poll::Ready(())
                })
                .await;
                {
                    // The request must not keep the owner lock while waiting.
                    let mut access = state.try_lock().unwrap();
                    if sign_out {
                        *access = Access::Closed;
                    } else if let Access::Active(owner) = &mut *access {
                        owner.last = Instant::now() - IDLE;
                    }
                }
                drop(held);
                assert!(matches!(waiting.await, Err(StatusCode::UNAUTHORIZED)));
                let peer = "192.0.2.1".parse().unwrap();
                assert!(sessions.lock().await.redeem(peer, pin.digits()).is_some());
            }
        }
    }
}
