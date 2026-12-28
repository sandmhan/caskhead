//! One owner per process, through native loopback or isolated loopback-only publication.
mod acquisition;
#[cfg(feature = "owner-ui")]
mod destinations;

const APPEARANCE: &str = r#"<script src="/owner/ui/assets/appearance.js"></script>"#;
mod archive;
mod barcode;
mod bottle_id;
mod collection;
mod contents;
mod convert;
mod dashboard;
mod dashboard_catalog;
mod dashboard_inventory;
mod dashboard_tastings;
mod entry;
mod export;
mod filters;
mod flight_change;
mod flight_controls;
mod flight_create;
mod flight_sheet;
mod flights;
mod import;
mod infinity;
mod infinity_command;
mod infinity_summary;
mod metadata;
mod pair;
mod photo;
mod print;
mod print_layout;
#[cfg(feature = "owner-ui")]
mod registry;
mod release;
mod saved_flights;
mod set_command;
mod sets;
mod tasting;
mod tasting_history;
#[cfg(feature = "owner-ui")]
mod ui;
mod wish;
mod wishlist;
use super::pwa;
use crate::{application::phone_credentials::PhoneSessions, desktop::DesktopAccess};
use std::{
    io::{self, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use constant_time_eq::constant_time_eq;
use tempfile::NamedTempFile;

const LAUNCH: Duration = Duration::from_secs(300);
const IDLE: Duration = Duration::from_secs(1800);
const ABSOLUTE: Duration = Duration::from_secs(28800);
const COOKIE: &str = "caskhead_owner";
const DISCONNECTED_PATH: &str = "/owner/disconnected";
const DISCONNECTED_PAGE: &str = include_str!("../desktop/disconnected.html");
const DRAFT_LINKS_TEMPLATE: &str = include_str!("owner/draft-links.html");
const CHRISTMAS_STRIP: &str = include_str!("owner/christmas.html");
const ATTRS: &str = "Path=/owner; HttpOnly; SameSite=Strict";

// No Debug, URL parameters or persisted sessions. Hex is safe in the cookie and hidden input.
fn secret() -> io::Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("random generator unavailable"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

enum Access {
    Waiting {
        token: String,
        start: Instant,
        _file: NamedTempFile,
    },
    Active(Session),
    Desktop {
        owner: Session,
        revoked: Arc<AtomicBool>,
    },
    Closed,
}

struct Session {
    session: String,
    csrf: String,
    start: Instant,
    last: Instant,
    filters: crate::domain::CollectionQuery,
    filter_version: u64,
    preview: Option<import::Grant>,
}

impl Session {
    fn new(session: String, now: Instant) -> io::Result<Self> {
        Ok(Self {
            session,
            csrf: secret()?,
            start: now,
            last: now,
            filters: Default::default(),
            filter_version: 0,
            preview: None,
        })
    }
}

impl Access {
    fn expire(&mut self, now: Instant) {
        let expired = match self {
            Self::Waiting { start, .. } => now.duration_since(*start) >= LAUNCH,
            Self::Active(Session { start, last, .. }) => {
                now.duration_since(*start) >= ABSOLUTE || now.duration_since(*last) >= IDLE
            }
            Self::Desktop { revoked, .. } => revoked.load(Ordering::Acquire),
            Self::Closed => false,
        };
        if expired {
            *self = Self::Closed;
        }
    }
}

type Shared = Arc<Mutex<Access>>;
type Reply = Result<Response, StatusCode>;

impl DesktopAccess {
    pub(crate) fn new() -> io::Result<Self> {
        Ok(Self {
            cookie: secret()?,
            revoked: Arc::new(AtomicBool::new(false)),
        })
    }

    fn access(&self, now: Instant) -> io::Result<Access> {
        Ok(Access::Desktop {
            owner: Session::new(self.credential().to_owned(), now)?,
            revoked: self.revoked.clone(),
        })
    }

    pub(crate) fn router(&self, port: u16, pool: &sqlx::SqlitePool) -> io::Result<Router> {
        Ok(owner_routes(
            port,
            pool,
            None,
            Default::default(),
            self.access(Instant::now())?,
            true,
        ))
    }

    #[cfg(feature = "ocr")]
    pub(crate) fn router_with_label(
        &self,
        port: u16,
        pool: &sqlx::SqlitePool,
        engine: crate::media::ocr::Tesseract,
    ) -> io::Result<Router> {
        Ok(build_owner_routes(
            port,
            pool,
            None,
            Default::default(),
            self.access(Instant::now())?,
            true,
            Some(engine),
        ))
    }
}

/// Add private owner sign-in to the health router, using a pool from
/// [`crate::storage::open`] in a private directory. Use the IPv4 loopback
/// listener returned by [`super::bind`] and its actual port. The only other
/// supported deployment is the isolated container bridge with the same port
/// published exclusively on host IPv4 loopback. Never serve on a LAN or public
/// interface, or use this router behind a proxy that rewrites Host or Origin.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool) -> std::io::Result<()> {
/// let listener = caskhead::web::bind(0).await?;
/// let router = caskhead::web::owner_router(listener.local_addr()?.port(), pool)?;
/// caskhead::web::serve(listener, router, std::future::pending()).await
/// # }
/// ```
pub fn owner_router(port: u16, pool: &sqlx::SqlitePool) -> io::Result<Router> {
    build_owner(port, pool, None, Default::default())
}

/// Like [`owner_router`], with authenticated POSTs to issue a PIN or revoke
/// phone access. Only serve on native loopback. Share the session lock with
/// the separate [`super::phone_router`]; never expose this router on the LAN.
///
/// ```no_run
/// # fn example(pool: &sqlx::SqlitePool) -> std::io::Result<()> {
/// use caskhead::web::{lan_address::LanAddress, owner_router_with_pairing, phone_router};
/// let address = LanAddress::parse("192.168.1.10", 8081).unwrap();
/// let sessions = std::sync::Arc::new(tokio::sync::Mutex::new(Default::default()));
/// let owner = owner_router_with_pairing(8080, pool, sessions.clone())?;
/// let phone = phone_router(address, sessions);
/// # Ok(()) }
/// ```
pub fn owner_router_with_pairing(
    port: u16,
    pool: &sqlx::SqlitePool,
    sessions: Arc<tokio::sync::Mutex<PhoneSessions>>,
) -> io::Result<Router> {
    build_owner(port, pool, Some(sessions), Default::default())
}

pub(super) fn build_owner(
    port: u16,
    pool: &sqlx::SqlitePool,
    sessions: Option<Arc<tokio::sync::Mutex<PhoneSessions>>>,
    transfers: super::MediaTransfers,
) -> io::Result<Router> {
    let options = pool.connect_options();
    let dir = options
        .get_filename()
        .parent()
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("expected a private data directory"))?;
    let token = secret()?;
    let mut file = tempfile::Builder::new()
        .prefix(&format!("owner-{port}-"))
        .suffix(".txt")
        .tempfile_in(dir)
        .map_err(|_| io::Error::other("cannot create private sign-in file"))?;
    writeln!(file, "{token}")?;
    Ok(owner_routes(
        port,
        pool,
        sessions,
        transfers,
        Access::Waiting {
            token,
            start: Instant::now(),
            _file: file,
        },
        false,
    ))
}

fn owner_routes(
    port: u16,
    pool: &sqlx::SqlitePool,
    sessions: Option<Arc<tokio::sync::Mutex<PhoneSessions>>>,
    transfers: super::MediaTransfers,
    access: Access,
    desktop: bool,
) -> Router {
    build_owner_routes(
        port,
        pool,
        sessions,
        transfers,
        access,
        desktop,
        #[cfg(feature = "ocr")]
        None,
    )
}

fn build_owner_routes(
    port: u16,
    pool: &sqlx::SqlitePool,
    sessions: Option<Arc<tokio::sync::Mutex<PhoneSessions>>>,
    transfers: super::MediaTransfers,
    access: Access,
    desktop: bool,
    #[cfg(feature = "ocr")] engine: Option<crate::media::ocr::Tesseract>,
) -> Router {
    let state = Arc::new(Mutex::new(access));
    let host = if port == 80 {
        "127.0.0.1".to_owned()
    } else {
        format!("127.0.0.1:{port}")
    };
    let downloads = export::Slot::default();
    let pairing = sessions.is_some();
    let owner = if desktop {
        // No login route, even for the exact Origin. The guard serves the
        // disconnected notice only after the window has lost its authority.
        Router::new()
            .route(DISCONNECTED_PATH, get(|| async { StatusCode::NOT_FOUND }))
            .route(
                barcode::CHECK,
                post(barcode::check).layer(DefaultBodyLimit::max(1024)),
            )
    } else {
        Router::new()
            .route("/owner/login", get(login_page).post(login))
            .route(
                "/owner/app.webmanifest",
                get(|| async { pwa::manifest(include_str!("pwa/owner.webmanifest")) }),
            )
            .route(
                "/owner/icon-180.png",
                get(|| async { pwa::icon(pwa::SMALL) }),
            )
            .route(
                "/owner/icon-192.png",
                get(|| async { pwa::icon(pwa::MEDIUM) }),
            )
            .route(
                "/owner/icon-512.png",
                get(|| async { pwa::icon(pwa::LARGE) }),
            )
    };
    let collection_routes = || {
        Router::new()
            .route("/owner/collection", get(collection::page))
            .route("/owner/collection/{page}", get(collection::page))
    };
    #[cfg(feature = "owner-ui")]
    let collection_routes = || {
        if super::candidate() {
            ui::routes()
        } else {
            collection_routes()
        }
    };
    let owner = owner
        .merge(collection_routes())
        .route(
            "/owner",
            get(move |state, headers| account(state, headers, pairing, desktop)),
        )
        .route("/owner/dashboard", get(dashboard::page))
        .route("/owner/import", get(import::page))
        .route("/owner/import.js", get(import::script))
        .route(
            import::PREVIEW,
            post(import::upload).layer(axum::Extension(downloads.clone())),
        )
        .route(
            import::COMMIT,
            post(import::upload).layer(axum::Extension(downloads.clone())),
        )
        .route("/owner/print/{version}", get(print::page))
        .route("/owner/print.css", get(print::style))
        .route(
            flights::PATH,
            post(flight_create::save)
                .layer(DefaultBodyLimit::max(flight_create::BODY_LIMIT))
                .get(flights::setup),
        )
        .route(saved_flights::PATH, get(saved_flights::first))
        .route("/owner/saved-flights/{before}", get(saved_flights::older))
        .route(
            flight_change::PATH,
            post(flight_change::save).layer(DefaultBodyLimit::max(flight_change::BODY_LIMIT)),
        )
        .route(
            infinity_command::PATH,
            post(infinity_command::save)
                .layer(DefaultBodyLimit::max(infinity_command::BODY_LIMIT))
                .get(infinity::index),
        )
        .route(
            sets::PATH,
            post(sets::save)
                .layer(DefaultBodyLimit::max(400 * 1024))
                .get(sets::index),
        )
        .route("/owner/sets.js", get(sets::script))
        .route("/owner/sets/page/{page}", get(sets::index))
        .route("/owner/sets/{id}", get(sets::detail))
        .route("/owner/sets/{id}/page/{page}", get(sets::detail))
        .route("/owner/infinity.js", get(infinity::script))
        .route("/owner/infinity/page/{page}", get(infinity::index))
        .route("/owner/infinity/{id}", get(infinity::detail))
        .route(
            "/owner/infinity/{id}/{shares}/{ledger}/{sources}",
            get(infinity::detail),
        )
        .route("/owner/flight-actions.js", get(flights::actions))
        .route("/owner/flights/{id}/results", get(flights::results))
        .route("/owner/flights.js", get(flights::script))
        .route("/owner/flights/{id}", get(flights::host))
        .route("/owner/flights/{id}/sheet", get(flights::sheet))
        .route("/owner/collection.css", get(collection::style))
        .route("/owner/bottle-id.js", get(bottle_id_script))
        .route("/owner/christmas.css", get(christmas_style))
        .route("/owner/christmas.js", get(christmas_script))
        .route("/owner/logout", post(logout))
        .route("/owner/form.js", get(form_script))
        .route("/owner/backup.js", get(export::backup_script))
        .route("/owner/history.js", get(history_script))
        .route("/owner/draft-links.js", get(draft_links_script))
        .route(
            "/owner/backup.zip",
            post(export::backup).layer(axum::Extension(downloads.clone())),
        )
        .layer(DefaultBodyLimit::max(128))
        .route("/owner/new.js", get(entry::script))
        .route("/owner/acquisition.js", get(acquisition::script))
        .route(
            acquisition::PATH,
            get(acquisition::current)
                .post(acquisition::save)
                .layer(DefaultBodyLimit::max(4096)),
        )
        .route("/owner/retirement.js", get(release::retirement_script))
        .route(
            release::RETIREMENT,
            get(release::impact)
                .post(release::retirement)
                .layer(DefaultBodyLimit::max(1024)),
        )
        .route("/owner/release.js", get(release::script))
        .route(
            release::PATH,
            get(release::current)
                .post(release::save)
                // 19 KiB of text even if every byte needs a six-byte JSON escape.
                .layer(DefaultBodyLimit::max(120 * 1024)),
        )
        .route("/owner/metadata.js", get(metadata::script))
        .route(
            metadata::PATH,
            get(metadata::current)
                .post(metadata::save)
                // Up to 36 KiB of names and text, each byte escaped as \u00XX, plus framing.
                .layer(DefaultBodyLimit::max(224 * 1024)),
        )
        .route("/owner/archive.js", get(archive::script))
        .route(
            archive::PATH,
            post(archive::save).layer(DefaultBodyLimit::max(1024)),
        )
        .route("/owner/contents.js", get(contents::script))
        .route(
            contents::PATH,
            post(contents::save).layer(DefaultBodyLimit::max(1024)),
        )
        .route("/owner/barcode.js", get(barcode::script))
        .route(
            barcode::PATH,
            post(barcode::save).layer(DefaultBodyLimit::max(1024)),
        )
        .route("/owner/tasting.js", get(tasting::script))
        .route(
            tasting::PATH,
            post(tasting::save)
                .layer(DefaultBodyLimit::max(tasting::BODY_LIMIT))
                .get(tasting_history::page),
        )
        .route("/owner/wish.js", get(wish::script))
        .route(
            wish::PATH,
            post(wish::save)
                .layer(DefaultBodyLimit::max(wish::BODY_LIMIT))
                .get(wishlist::page),
        )
        .route("/owner/convert.js", get(convert::script))
        .route(
            convert::PATH,
            post(convert::save).layer(DefaultBodyLimit::max(convert::BODY_LIMIT)),
        )
        .route("/owner/photo.js", get(photo::script))
        .route("/owner/tasting-history.js", get(tasting_history::script))
        .route("/owner/wishlist.js", get(wishlist::script))
        .route(
            entry::PATH,
            get(entry::form)
                .post(entry::save)
                .layer(DefaultBodyLimit::max(12 * 1024)),
        )
        .route(
            photo::PATH,
            get(photo::current)
                .post(photo::upload)
                .layer(axum::Extension(transfers.clone())),
        )
        .route(
            "/owner/export.csv",
            get(export::download).layer(axum::Extension(downloads)),
        )
        .layer(axum::Extension(pool.clone()))
        .route("/owner/filters.js", get(filters::script))
        .route(
            filters::PATH,
            post(filters::apply).layer(DefaultBodyLimit::max(12 * 1024)),
        );
    let owner = if let Some(sessions) = sessions {
        owner.merge(
            Router::new()
                .route("/owner/pair.js", get(pair::script))
                .route("/owner/pair/challenge", post(pair::challenge))
                .route("/owner/pair/revoke", post(pair::revoke))
                .layer(DefaultBodyLimit::max(pair::FORM_LIMIT))
                .layer(axum::Extension(sessions)),
        )
    } else {
        owner
    };
    #[cfg(feature = "ocr")]
    let owner = if let Some(engine) = engine {
        owner
            .route("/owner/label.js", get(entry::label_script))
            .route(
                entry::LABEL_SCAN,
                post(entry::scan_label).layer(axum::Extension(transfers.clone())),
            )
            .route(
                entry::LABEL_SAVE,
                post(entry::save_scanned)
                    .layer::<_, std::convert::Infallible>(axum::Extension(transfers))
                    .layer(axum::Extension(pool.clone())),
            )
            .layer(axum::Extension(engine))
    } else {
        owner
    };
    let owner = owner
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(
            OwnerGuard {
                host,
                desktop: desktop.then_some(state),
            },
            guard,
        ));
    super::router(port).merge(owner)
}

fn unique(headers: &HeaderMap, key: HeaderName) -> Option<&str> {
    let mut all = headers.get_all(key).iter();
    let first = all.next()?.to_str().ok()?;
    all.next().is_none().then_some(first)
}

// Private reads and raw PNG requests keep their selectors out of URLs.
fn target(state: &Shared, headers: &HeaderMap) -> Result<crate::domain::BottleId, StatusCode> {
    selector(state, headers, "x-caskhead-bottle").map(crate::domain::BottleId)
}

fn selector(
    state: &Shared,
    headers: &HeaderMap,
    key: &'static str,
) -> Result<[u8; 16], StatusCode> {
    authorize_read(state, headers)?;
    entry::identifier(unique(headers, HeaderName::from_static(key)).ok_or(StatusCode::BAD_REQUEST)?)
}

fn authorize_read(state: &Shared, headers: &HeaderMap) -> Result<(), StatusCode> {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let owner = authenticate(&mut access, headers, Instant::now())?;
    let csrf =
        unique(headers, HeaderName::from_static("x-caskhead-csrf")).ok_or(StatusCode::FORBIDDEN)?;
    if !constant_time_eq(csrf.as_bytes(), owner.csrf.as_bytes()) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

fn target_revision(headers: &HeaderMap) -> Result<i64, StatusCode> {
    entry::version(
        unique(headers, HeaderName::from_static("x-caskhead-revision"))
            .ok_or(StatusCode::BAD_REQUEST)?,
    )
}

fn recheck(state: &Shared, headers: &HeaderMap) -> Result<(), StatusCode> {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let now = Instant::now();
    authenticate(&mut access, headers, now)?.last = now;
    Ok(())
}

#[derive(Clone)]
struct OwnerGuard {
    host: String,
    desktop: Option<Shared>,
}

impl OwnerGuard {
    fn admit(&self, headers: &HeaderMap) -> Result<(), StatusCode> {
        // In the desktop, private assets and method fallbacks also need proof.
        // The existing handlers still recheck session/CSRF at their boundaries.
        if let Some(state) = &self.desktop {
            let mut access = state
                .lock()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            authenticate(&mut access, headers, Instant::now())?;
        }
        Ok(())
    }
}

async fn guard(State(policy): State<OwnerGuard>, req: Request, next: Next) -> Response {
    let host = &policy.host;
    let is_get = req.method() == Method::GET;
    let headers = req.headers();
    let path = req.uri().path();
    let install_page =
        is_get && policy.desktop.is_none() && matches!(path, "/owner/login" | "/owner/collection");
    let label_request = is_label_path(path);
    let content_type = match path {
        #[cfg(feature = "owner-ui")]
        registry::PATH => "application/json",
        filters::PATH
        | entry::PATH
        | contents::PATH
        | archive::PATH
        | barcode::PATH
        | barcode::CHECK
        | acquisition::PATH
        | release::PATH
        | release::RETIREMENT
        | metadata::PATH
        | tasting::PATH
        | wish::PATH
        | infinity_command::PATH
        | sets::PATH
        | flight_change::PATH
        | flights::PATH
        | convert::PATH => "application/json",
        import::PREVIEW | import::COMMIT => "text/csv",
        photo::PATH => "image/png",
        #[cfg(feature = "ocr")]
        entry::LABEL_SCAN => "image/png",
        #[cfg(feature = "ocr")]
        entry::LABEL_SAVE => "application/json",
        _ => "application/x-www-form-urlencoded",
    };
    let mut response = if unique(headers, header::HOST) != Some(host.as_str())
        || req.uri().query().is_some()
        || req.uri().authority().is_some()
    {
        StatusCode::BAD_REQUEST.into_response()
    } else if req.method() == Method::POST
        && unique(headers, header::ORIGIN) != Some(format!("http://{host}").as_str())
    {
        StatusCode::FORBIDDEN.into_response()
    } else if req.method() == Method::POST
        && (unique(headers, header::CONTENT_TYPE) != Some(content_type)
            || (label_request && headers.contains_key(header::CONTENT_ENCODING)))
    {
        StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response()
    } else if let Err(status) = policy.admit(headers) {
        status.into_response()
    } else {
        #[cfg(feature = "owner-ui")]
        let overview_get = is_get && path == "/owner/ui/overview";
        let collection_get = is_get
            && (path == "/owner/collection"
                || path.starts_with("/owner/collection/")
                || path.starts_with("/owner/ui/legacy/")
                || path.starts_with("/owner/ui/actions/"));
        // Leave time for the bounded local engine and stay below the socket deadline.
        let budget = if label_request { 14 } else { 5 };
        match tokio::time::timeout(Duration::from_secs(budget), next.run(req)).await {
            Ok(response) => response,
            Err(_) if collection_get => collection::timed_out(policy.desktop.is_some()),
            #[cfg(feature = "owner-ui")]
            Err(_) if overview_get => {
                let html = entry::editor_links(
                    dashboard::overview_document(None),
                    policy.desktop.is_some(),
                );
                (StatusCode::REQUEST_TIMEOUT, Html(html)).into_response()
            }
            Err(_) => StatusCode::REQUEST_TIMEOUT.into_response(),
        }
    };
    // A history reload after logout is a full page navigation, not a form submission.
    if is_get && response.status() == StatusCode::UNAUTHORIZED {
        let page = if policy.desktop.is_some() {
            DISCONNECTED_PAGE
        } else {
            include_str!("signed-out.html")
        };
        response = (StatusCode::UNAUTHORIZED, Html(page)).into_response();
    }
    let csp = if install_page && response.status() == StatusCode::OK {
        "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; manifest-src 'self'; img-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'"
    } else {
        "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'"
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(csp),
    );
    response
}

fn is_label_path(path: &str) -> bool {
    #[cfg(feature = "ocr")]
    {
        matches!(path, entry::LABEL_SCAN | entry::LABEL_SAVE)
    }
    #[cfg(not(feature = "ocr"))]
    {
        let _ = path;
        false
    }
}

async fn login(State(state): State<Shared>, body: Bytes) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let now = Instant::now();
    access.expire(now);
    let Access::Waiting { token, .. } = &*access else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    // Only a single raw lowercase hex value is valid. No aliases or duplicate fields.
    if !constant_time_eq(&body, format!("token={token}").as_bytes()) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let owner = Session::new(
        secret().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
        now,
    )
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let cookie = format!("{COOKIE}={}; {ATTRS}", owner.session);
    *access = Access::Active(owner);
    Ok((
        [(header::SET_COOKIE, cookie)],
        Redirect::to("/owner/collection"),
    )
        .into_response())
}

fn authenticate<'a>(
    access: &'a mut Access,
    headers: &HeaderMap,
    now: Instant,
) -> Result<&'a mut Session, StatusCode> {
    access.expire(now);
    let owner = match access {
        Access::Active(owner) | Access::Desktop { owner, .. } => owner,
        _ => return Err(StatusCode::UNAUTHORIZED),
    };
    let cookies = unique(headers, header::COOKIE).ok_or(StatusCode::UNAUTHORIZED)?;
    let mut values = cookies
        .split(';')
        .filter_map(|item| item.trim().split_once('='))
        .filter(|(name, _)| *name == COOKIE);
    let (_, value) = values.next().ok_or(StatusCode::UNAUTHORIZED)?;
    if values.next().is_some() || !constant_time_eq(value.as_bytes(), owner.session.as_bytes()) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(owner)
}

async fn account(
    State(state): State<Shared>,
    headers: HeaderMap,
    pairing: bool,
    desktop: bool,
) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, &headers, now)?;
    owner.last = now;
    let controls = if pairing {
        include_str!("owner/pair.html")
    } else {
        ""
    };
    let template = if desktop {
        include_str!("../desktop/settings.html")
    } else {
        include_str!("account.html")
    };
    let mut template = template.to_owned();
    if super::candidate() {
        let settings = format!(
            r#"<section aria-label="Appearance"><h2>Appearance</h2>
<label for="appearance-mode">Owner workspace · this tab</label>
<select id="appearance-mode"><option value="system">System</option><option value="paper">Paper</option><option value="night">Night</option></select>
<p role="status" id="appearance-status"></p>
<p>Christmas decorations are separate, here and in Collection.</p>{CHRISTMAS_STRIP}</section>"#
        );
        template = template.replace("</head>", &format!(r#"{APPEARANCE}<link rel="stylesheet" href="/owner/christmas.css"><script defer src="/owner/christmas.js"></script></head>"#))
            .replace("</h1>", &format!("</h1>{settings}"))
            .replace("<h2>Full backup</h2>", r#"<h2 id="full-backup" tabindex="-1">Full backup</h2>"#)
            .replace("/owner/dashboard\">View dashboard", "/owner/ui/overview\">Overview");
    }
    Ok(Html(
        template
            .replace("{draft_links_mode}", draft_links_mode(desktop))
            .replace("{pairing}", controls)
            .replace("{csrf}", &owner.csrf),
    )
    .into_response())
}

async fn logout(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let desktop = matches!(*access, Access::Desktop { .. });
    let csrf = &authenticate(&mut access, &headers, Instant::now())?.csrf;
    if !constant_time_eq(&body, format!("csrf={csrf}").as_bytes()) {
        return Err(StatusCode::FORBIDDEN);
    }
    *access = Access::Closed;
    let cookie = format!("{COOKIE}=; Max-Age=0; {ATTRS}");
    let destination = if desktop {
        DISCONNECTED_PATH
    } else {
        "/owner/login"
    };
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(destination)).into_response())
}

async fn login_page(State(state): State<Shared>, headers: HeaderMap) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    // The authenticated collection read, not this shortcut, refreshes idle time.
    if authenticate(&mut access, &headers, Instant::now()).is_ok() {
        return Ok(Redirect::to("/owner/collection").into_response());
    }
    Ok(Html(include_str!("login.html")).into_response())
}
async fn history_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("history.js"),
    )
}

async fn christmas_style() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("owner/christmas.css"),
    )
}

async fn bottle_id_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("owner/bottle-id.js"),
    )
}

async fn christmas_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("owner/christmas.js"),
    )
}

fn collection_html(mut html: String, desktop: bool, path: &str) -> Html<String> {
    if !desktop
        && path == "/owner/collection"
        && let Some(end) = html.find("</head>")
    {
        html.insert_str(
            end,
            r#"<link rel="manifest" href="/owner/app.webmanifest">
<link rel="apple-touch-icon" href="/owner/icon-180.png">"#,
        );
    }
    Html(html)
}

// Presentation only. The viewer still enforces its own file policy; these
// attributes neither grant access nor cause the client to renew a session.
fn draft_links_mode(desktop: bool) -> &'static str {
    viewer_attributes(desktop, cfg!(target_os = "macos"))
}

fn viewer_attributes(desktop: bool, macos: bool) -> &'static str {
    match (desktop, macos) {
        (false, _) => "",
        (true, false) => {
            r#" data-native-desktop data-native-recovery="Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.""#
        }
        (true, true) => {
            r#" data-native-desktop data-native-recovery="Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead." data-native-files-unavailable"#
        }
    }
}

async fn draft_links_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("owner/draft-links.js"),
    )
}

async fn form_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("form.js"),
    )
}

#[cfg(test)]
#[path = "../desktop/owner_tests.rs"]
mod desktop_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_and_secondary_collection_views_do_not_request_install_assets() {
        let page = "<html><head></head><body></body></html>";
        for (desktop, path) in [
            (true, "/owner/collection"),
            (false, "/owner/collection/2"),
            (false, "/owner/ui/legacy/1"),
        ] {
            assert_eq!(collection_html(page.to_owned(), desktop, path).0, page);
        }
    }

    #[tokio::test]
    async fn backup_download_keeps_admission_on_disconnect_and_rechecks_logout() {
        use axum::Extension;
        use std::task::Poll;
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        let slot = export::Slot::default();
        for disconnect in [true, false] {
            let now = Instant::now();
            let csrf = secret().unwrap();
            let session = secret().unwrap();
            let mut headers = HeaderMap::new();
            headers.insert(
                header::COOKIE,
                format!("{COOKIE}={session}").parse().unwrap(),
            );
            let state = Arc::new(Mutex::new(Access::Active(Session {
                session,
                csrf: csrf.clone(),
                preview: None,
                start: now,
                last: now,
                filters: Default::default(),
                filter_version: 0,
            })));
            let mut pending = Box::pin(export::backup(
                State(state.clone()),
                Extension(pool.clone()),
                Extension(slot.clone()),
                headers,
                format!("csrf={csrf}&confirm=full").into(),
            ));
            // Poll once on this single-thread runtime. The spawned ZIP task
            // has the slot but cannot have run yet.
            std::future::poll_fn(|cx| {
                assert!(pending.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            if disconnect {
                drop(pending);
                assert!(slot.try_lock().is_err());
                drop(
                    tokio::time::timeout(Duration::from_secs(5), slot.lock())
                        .await
                        .unwrap(),
                );
            } else {
                *state.lock().unwrap() = Access::Closed;
                assert!(matches!(pending.await, Err(StatusCode::UNAUTHORIZED)));
                assert!(slot.try_lock().is_ok());
            }
        }
        pool.close().await;
    }

    #[tokio::test]
    async fn sign_in_lands_on_collection_and_reuses_only_a_current_owner_session() {
        crate::ui_process::legacy_ui!(native sign_in_lands_on_collection_and_reuses_only_a_current_owner_session);
        use axum::{
            body::{Body, to_bytes},
            extract::ConnectInfo,
            http::Request,
        };
        use hyper::service::Service;
        use hyper_util::service::TowerToHyperService;
        use std::net::SocketAddr;

        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        let router = crate::web::owner_router(8080, &pool).unwrap();
        let launch_file = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|file| file.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("owner-8080-")
            })
            .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                launch_file.metadata().unwrap().permissions().mode() & 0o077,
                0
            );
        }
        let code = std::fs::read_to_string(&launch_file).unwrap();
        // A host-loopback publication can arrive from a non-loopback bridge
        // peer. Neither the peer address nor forwarding headers confer access.
        let peer = "192.0.2.1:40001".parse::<SocketAddr>().unwrap();
        let send = |mut request: Request<Body>| {
            request.extensions_mut().insert(ConnectInfo(peer));
            TowerToHyperService::new(router.clone()).call(request)
        };
        let get = |path, cookie: Option<&str>| {
            let mut request = Request::get(path).header(header::HOST, "127.0.0.1:8080");
            if let Some(cookie) = cookie {
                request = request.header(header::COOKIE, cookie);
            }
            request.body(Body::empty()).unwrap()
        };
        let post = |path, body: String, cookie: Option<&str>| {
            let mut request = Request::post(path)
                .header(header::HOST, "127.0.0.1:8080")
                .header(header::ORIGIN, "http://127.0.0.1:8080")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            if let Some(cookie) = cookie {
                request = request.header(header::COOKIE, cookie);
            }
            request.body(Body::from(body)).unwrap()
        };
        let login = || post("/owner/login", format!("token={}", code.trim_end()), None);
        assert_eq!(
            send(get("/healthz", None)).await.unwrap().status(),
            StatusCode::OK
        );
        let initial = send(get("/owner/login", None)).await.unwrap();
        assert_eq!(initial.status(), StatusCode::OK);
        assert!(launch_file.exists());
        for (name, value, status) in [
            (
                header::HOST,
                "untrusted.invalid:8080",
                StatusCode::BAD_REQUEST,
            ),
            (
                header::ORIGIN,
                "http://untrusted.invalid:8080",
                StatusCode::FORBIDDEN,
            ),
        ] {
            let mut request = login();
            request
                .headers_mut()
                .insert(name, HeaderValue::from_static(value));
            request.headers_mut().insert(
                "forwarded",
                HeaderValue::from_static("for=127.0.0.1;host=\"127.0.0.1:8080\";proto=http"),
            );
            request.headers_mut().insert(
                "x-forwarded-host",
                HeaderValue::from_static("127.0.0.1:8080"),
            );
            assert_eq!(send(request).await.unwrap().status(), status);
            assert!(launch_file.exists());
        }

        let signed_in = send(login()).await.unwrap();
        assert_eq!(signed_in.status(), StatusCode::SEE_OTHER);
        assert_eq!(signed_in.headers()[header::LOCATION], "/owner/collection");
        assert!(!launch_file.exists());
        let cookie_header = signed_in.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie_header.ends_with("; Path=/owner; HttpOnly; SameSite=Strict"));
        let cookie = cookie_header.split(';').next().unwrap();
        assert_eq!(
            send(login()).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );

        let returning = send(get("/owner/login", Some(cookie))).await.unwrap();
        assert_eq!(returning.status(), StatusCode::SEE_OTHER);
        assert_eq!(returning.headers()[header::LOCATION], "/owner/collection");
        assert_eq!(returning.headers()[header::CACHE_CONTROL], "no-store");
        assert!(!returning.headers().contains_key(header::SET_COOKIE));
        let duplicate = format!("{cookie}; {cookie}");
        for invalid in [
            None,
            Some("caskhead_owner=invalid"),
            Some(duplicate.as_str()),
        ] {
            let login = send(get("/owner/login", invalid)).await.unwrap();
            assert_eq!(login.status(), StatusCode::OK);
            let private = send(get("/owner/collection", invalid)).await.unwrap();
            assert_eq!(private.status(), StatusCode::UNAUTHORIZED);
        }
        let collection = send(get("/owner/collection", Some(cookie))).await.unwrap();
        assert_eq!(collection.status(), StatusCode::OK);
        let bytes = to_bytes(collection.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&bytes).unwrap();
        assert!(html.contains("<a href=\"/owner\">Owner session</a>"));
        assert!(html.contains("<script src=\"/owner/history.js\"></script>"));
        assert!(html.contains("id=\"christmas-toggle\""));
        for path in ["/owner/new", "/owner/dashboard", "/owner/import"] {
            assert_eq!(
                send(get(path, Some(cookie))).await.unwrap().status(),
                StatusCode::OK
            );
        }

        let account = send(get("/owner", Some(cookie))).await.unwrap();
        assert_eq!(account.status(), StatusCode::OK);
        let bytes = to_bytes(account.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&bytes).unwrap();
        let csrf = html
            .split_once("name=\"csrf\" value=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        for path in ["/owner/pair.js", "/mobile"] {
            assert_eq!(
                send(get(path, Some(cookie))).await.unwrap().status(),
                StatusCode::NOT_FOUND
            );
        }
        let denied = send(post("/owner/logout", "csrf=invalid".into(), Some(cookie)))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        assert!(!denied.headers().contains_key(header::SET_COOKIE));
        let signed_out = send(post("/owner/logout", format!("csrf={csrf}"), Some(cookie)))
            .await
            .unwrap();
        assert_eq!(signed_out.status(), StatusCode::SEE_OTHER);
        assert_eq!(signed_out.headers()[header::LOCATION], "/owner/login");
        assert!(
            signed_out.headers()[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .contains("Max-Age=0")
        );
        assert_eq!(
            send(get("/owner/login", Some(cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            send(get("/owner/collection", Some(cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn login_page_shortcut_does_not_extend_or_restore_a_session() {
        let now = Instant::now();
        let start = now - IDLE;
        let last = now - Duration::from_secs(1);
        let session = "a1".repeat(32);
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            format!("{COOKIE}={session}").parse().unwrap(),
        );
        let state = Arc::new(Mutex::new(Access::Active(Session {
            session,
            csrf: "b2".repeat(32),
            start,
            last,
            filters: Default::default(),
            filter_version: 0,
            preview: None,
        })));
        let current = login_page(State(state.clone()), headers.clone())
            .await
            .unwrap();
        assert_eq!(current.status(), StatusCode::SEE_OTHER);
        {
            let mut access = state.lock().unwrap();
            let Access::Active(owner) = &mut *access else {
                panic!("expected current session")
            };
            assert_eq!(owner.last, last);
            owner.last = start;
        }
        let expired = login_page(State(state.clone()), headers).await.unwrap();
        assert_eq!(expired.status(), StatusCode::OK);
        assert!(!expired.headers().contains_key(header::SET_COOKIE));
        assert!(matches!(*state.lock().unwrap(), Access::Closed));
    }

    #[test]
    fn sign_in_deadlines_are_exclusive() {
        let start = Instant::now();
        let mut launch = Access::Waiting {
            token: secret().unwrap(),
            start,
            _file: NamedTempFile::new().unwrap(),
        };
        launch.expire(start + Duration::from_secs(299));
        assert!(matches!(launch, Access::Waiting { .. }));
        launch.expire(start + Duration::from_secs(300));
        assert!(matches!(launch, Access::Closed));
        for (last_activity, limit) in [(0, 1800), (28790, 28800)] {
            let mut active = Access::Active(Session {
                session: secret().unwrap(),
                csrf: secret().unwrap(),
                preview: None,
                start,
                last: start + Duration::from_secs(last_activity),
                filters: Default::default(),
                filter_version: 0,
            });
            active.expire(start + Duration::from_secs(limit - 1));
            assert!(matches!(active, Access::Active(_)));
            active.expire(start + Duration::from_secs(limit));
            assert!(matches!(active, Access::Closed));
        }
    }
}
