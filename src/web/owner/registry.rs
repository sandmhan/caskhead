//! Read-only discovery from a local, process-configured spirits registry snapshot.
use super::{Reply, Shared, authorize_read, recheck};
use crate::domain::{Barcode, Symbology};
use axum::{
    Extension,
    body::to_bytes,
    extract::{Request, State},
    http::{StatusCode, Uri, header, uri::Scheme},
    response::IntoResponse,
};
use rustix::fs::{Mode, OFlags, open};
use serde::{Deserialize, Deserializer, Serialize, de};
use std::{
    collections::HashSet,
    ffi::OsString,
    fmt,
    fs::{self, File},
    io::Read,
    marker::PhantomData,
    path::Path,
    sync::Arc,
    time::Duration,
};
use tokio::sync::{Semaphore, watch};

pub(super) const PATH: &str = "/owner/ui/catalog";
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_SOURCES: usize = 16;
const MAX_ENTRIES: usize = 40_000;
const PAGE_SIZE: usize = 10;
// 128 decoded bytes can expand sixfold as JSON escapes.
const QUERY_BODY: usize = 1024;
const QUERY_BYTES: usize = 128;

#[derive(Clone)]
pub(super) struct Service {
    ready: watch::Receiver<Option<Arc<Snapshot>>>,
    work: Arc<Semaphore>,
}

impl Service {
    pub(super) fn configured() -> Self {
        Self::start(std::env::var_os("CASKHEAD_CATALOG"))
    }

    fn start(path: Option<OsString>) -> Self {
        let (send, ready) = watch::channel(None);
        if let Some(path) = path {
            // Router construction is synchronous and need not be in Tokio.
            // One worker owns the only load attempt; request cancellation cannot
            // restart it. A closed channel without a snapshot means unavailable.
            let _ = std::thread::Builder::new()
                .name("caskhead-catalog".into())
                .spawn(move || {
                    if let Some(snapshot) = Snapshot::load(Path::new(&path)) {
                        let _ = send.send(Some(Arc::new(snapshot)));
                    }
                });
        }
        Self {
            ready,
            work: Arc::new(Semaphore::new(1)),
        }
    }

    async fn snapshot(&self) -> Option<Arc<Snapshot>> {
        let mut ready = self.ready.clone();
        // Allow startup to complete without blocking a runtime thread; a slow
        // local filesystem never keeps discovery from reporting unavailability.
        let snapshot =
            tokio::time::timeout(Duration::from_secs(2), ready.wait_for(Option::is_some))
                .await
                .ok()?
                .ok()?;
        snapshot.clone()
    }
}

pub(super) async fn lookup(
    State(state): State<Shared>,
    Extension(service): Extension<Service>,
    Extension(pool): Extension<sqlx::SqlitePool>,
    request: Request,
) -> Reply {
    let (parts, body) = request.into_parts();
    let headers = &parts.headers;
    authorize_read(&state, headers)?;
    if headers.contains_key(header::CONTENT_ENCODING) {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let bytes = to_bytes(body, QUERY_BODY)
        .await
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    authorize_read(&state, headers)?;
    let Object(query) =
        serde_json::from_slice::<Object<Query>>(&bytes).map_err(|_| StatusCode::BAD_REQUEST)?;
    if query.q.len() > QUERY_BYTES
        || !(1..=MAX_ENTRIES / PAGE_SIZE).contains(&query.page)
        || !valid_facets(query.year, query.package_ml)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let compare = headers.contains_key("x-caskhead-compare");
    if compare
        && super::unique(
            headers,
            header::HeaderName::from_static("x-caskhead-compare"),
        ) != Some("1")
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let snapshot = service.snapshot().await;
    authorize_read(&state, headers)?;
    let snapshot = snapshot.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let permit = service
        .work
        .acquire_owned()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    authorize_read(&state, headers)?;
    // Missing or over-budget evidence never prevents ordinary catalog search.
    let labels = if compare {
        tokio::time::timeout(
            Duration::from_secs(1),
            crate::storage::catalog::comparison_labels(&pool),
        )
        .await
        .ok()
        .flatten()
    } else {
        None
    };
    let result = tokio::task::spawn_blocking(move || {
        // Keep the slot even if the client disconnects. No request reads or
        // parses the file, and the catalogue scan stays off async worker threads.
        let _permit = permit;
        let mut page = snapshot.search(&query);
        if let Some(labels) = labels {
            page.comparison = Some(compare_page(&page.entries, labels));
        }
        serde_json::to_string(&page)
    })
    .await;
    recheck(&state, headers)?;
    let body = result
        .ok()
        .and_then(Result::ok)
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], body).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    q: String,
    page: usize,
    year: Option<u16>,
    package_ml: Option<u32>,
}

fn valid_facets(year: Option<u16>, package_ml: Option<u32>) -> bool {
    year.is_none_or(|year| (1000..=9999).contains(&year))
        && package_ml.is_none_or(|ml| (1..=100_000).contains(&ml))
}

#[derive(Serialize)]
struct Page<'a> {
    version: &'a str,
    sources: &'a [Source],
    entries: Vec<&'a Entry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comparison: Option<Vec<Evidence>>,
    total: usize,
    page: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    version: String,
    #[serde(deserialize_with = "records::<_, _, MAX_SOURCES>")]
    sources: Vec<Source>,
    #[serde(deserialize_with = "records::<_, _, MAX_ENTRIES>")]
    entries: Vec<Entry>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Source {
    id: String,
    title: String,
    url: String,
    license: String,
    changes: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    source: String,
    family: String,
    name: String,
    brand: Option<String>,
    kind: Option<String>,
    distillery: Option<String>,
    age_years: Option<u8>,
    abv_bp: Option<u16>,
    batch: Option<String>,
    year: Option<u16>,
    mash_bill: Option<String>,
    cask: Option<String>,
    package_ml: Option<u32>,
    gtin14: Option<String>,
    #[serde(default)]
    template: bool,
}

struct IndexedEntry {
    record: Entry,
    text: String,
}

struct Snapshot {
    version: String,
    sources: Vec<Source>,
    entries: Vec<IndexedEntry>,
}

impl Snapshot {
    fn load(path: &Path) -> Option<Self> {
        // Start with a type check to avoid opening visible devices. Check the
        // opened descriptor as well; never follow a final symlink or wait for
        // a writer if the path became a FIFO between the two checks.
        if !fs::symlink_metadata(path).ok()?.is_file() {
            return None;
        }
        let flags =
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY;
        let file = File::from(open(path, flags, Mode::empty()).ok()?);
        let metadata = file.metadata().ok()?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
            return None;
        }
        let mut bytes = Vec::with_capacity(metadata.len() as usize + 1);
        // The sentinel byte catches growth after the metadata check.
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        Self::parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let Object(Document {
            format,
            version,
            sources,
            entries,
        }) = serde_json::from_slice::<Object<Document>>(bytes).ok()?;
        if format != "spirits-registry/v1"
            || !identifier(&version)
            || sources.is_empty()
            || entries.is_empty()
        {
            return None;
        }
        let mut source_ids = HashSet::with_capacity(sources.len());
        for source in &sources {
            if !identifier(&source.id)
                || !source_ids.insert(source.id.as_str())
                || !source.valid_metadata()
            {
                return None;
            }
        }
        let mut entry_ids = HashSet::with_capacity(entries.len());
        for entry in &entries {
            if !source_ids.contains(entry.source.as_str())
                || !entry_ids.insert(entry.id.as_str())
                || !entry.valid_metadata()
            {
                return None;
            }
        }
        let entries = entries
            .into_iter()
            .map(|record| {
                let text = record
                    .search_fields()
                    .into_iter()
                    .flatten()
                    .map(str::to_lowercase)
                    .collect::<Vec<_>>()
                    .join(" ");
                IndexedEntry { record, text }
            })
            .collect();
        Some(Self {
            version,
            sources,
            entries,
        })
    }

    fn search(&self, query: &Query) -> Page<'_> {
        let keys = barcode_keys(query.q.trim());
        let exact = keys.iter().any(Option::is_some);
        let lowercase = query.q.to_lowercase();
        let tokens = lowercase.split_whitespace();
        let mut entries = Vec::with_capacity(PAGE_SIZE);
        let mut total = 0;
        let start = (query.page - 1) * PAGE_SIZE;
        // The snapshot's curated order is preserved. No deduplication by
        // family, source, product name or barcode.
        for entry in &self.entries {
            let row = &entry.record;
            if query.year.is_some_and(|y| row.year != Some(y))
                || query.package_ml.is_some_and(|m| row.package_ml != Some(m))
            {
                continue;
            }
            let matches = if exact {
                keys.iter()
                    .flatten()
                    .any(|key| row.gtin14.as_deref() == Some(key.as_str()))
            } else {
                tokens.clone().all(|token| entry.text.contains(token))
            };
            if matches {
                if total >= start && entries.len() < PAGE_SIZE {
                    entries.push(row);
                }
                total += 1;
            }
        }
        Page {
            version: &self.version,
            sources: &self.sources,
            entries,
            comparison: None,
            total,
            page: query.page,
        }
    }
}

#[derive(Default, Serialize)]
struct Evidence {
    shelf: bool,
    wish: bool,
    conflict: bool,
}

fn normalized(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

// Compare both the original name and the editor's optional batch suffix. Keep
// punctuation and leading zeros; ambiguous names can flag multiple entries.
fn qualified(full: &str, base: &str, batch: Option<&str>) -> bool {
    let Some(suffix) = full.strip_prefix(base) else {
        return false;
    };
    let Some(batch) = batch else {
        return false;
    };
    // catalogEdition omits the extra "Batch " for /^batch\b/i. Only accept
    // that spelling with the editor's separator and the entire literal batch.
    if suffix.strip_prefix(" · ") == Some(batch) {
        return batch.strip_prefix("batch").is_some_and(|tail| {
            !tail.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        });
    }
    suffix
        .strip_prefix(" · batch ")
        .or_else(|| suffix.strip_prefix(" batch "))
        == Some(batch_key(batch))
}

fn batch_key(value: &str) -> &str {
    value.strip_prefix("batch ").unwrap_or(value)
}

fn compare_page(
    entries: &[&Entry],
    mut labels: Vec<crate::storage::catalog::ComparisonLabel>,
) -> Vec<Evidence> {
    for label in &mut labels {
        label.name = normalized(&label.name);
        label.batch = label.batch.as_deref().map(normalized);
    }
    entries
        .iter()
        .map(|entry| {
            let name = normalized(&entry.name);
            let batch = entry.batch.as_deref().map(normalized);
            let mut evidence = Evidence::default();
            for label in &labels {
                if label.name != name
                    && !qualified(&label.name, &name, batch.as_deref())
                    && !qualified(&name, &label.name, label.batch.as_deref())
                {
                    continue;
                }
                if batch
                    .as_ref()
                    .zip(label.batch.as_ref())
                    .is_some_and(|(a, b)| batch_key(a) != batch_key(b))
                    || entry.year.zip(label.year).is_some_and(|(a, b)| a != b)
                {
                    evidence.conflict = true;
                } else if label.wish {
                    evidence.wish = true;
                } else {
                    evidence.shelf = true;
                }
            }
            evidence
        })
        .collect()
}

impl Source {
    fn valid_metadata(&self) -> bool {
        text(&self.title, 512)
            && text(&self.license, 512)
            && text(&self.changes, 2048)
            && text(&self.url, 2048)
            && !self.url.contains(char::is_whitespace)
            && !self.url.contains('\\')
            && self.url.parse::<Uri>().is_ok_and(|uri| {
                uri.scheme() == Some(&Scheme::HTTPS)
                    && uri.authority().is_some_and(|authority| {
                        // An HTTP authority can parse with a malformed port.
                        let full = authority.as_str();
                        full.is_ascii()
                            && !full.contains('@')
                            && !authority.host().is_empty()
                            && (full == authority.host() || authority.port_u16().is_some())
                    })
            })
    }
}

impl Entry {
    fn search_fields(&self) -> [Option<&str>; 5] {
        [
            Some(&self.name),
            self.kind.as_deref(),
            self.brand.as_deref(),
            self.batch.as_deref(),
            self.distillery.as_deref(),
        ]
    }

    fn valid_metadata(&self) -> bool {
        namespaced(&self.id, &self.source)
            && namespaced(&self.family, &self.source)
            && self
                .search_fields()
                .into_iter()
                .chain([self.mash_bill.as_deref(), self.cask.as_deref()])
                .flatten()
                .all(|s| text(s, 512))
            && self.abv_bp.is_none_or(|abv| abv <= 10_000)
            && valid_facets(self.year, self.package_ml)
            && self.gtin14.as_deref().is_none_or(valid_gtin14)
    }
}

fn identifier(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
}

fn namespaced(s: &str, source: &str) -> bool {
    identifier(s)
        && s.strip_prefix(source)
            .and_then(|rest| rest.strip_prefix(':'))
            .is_some_and(|id| !id.is_empty())
}

fn text(s: &str, max: usize) -> bool {
    s.len() <= max && !s.trim().is_empty() && !s.contains(char::is_control)
}

fn valid_gtin14(s: &str) -> bool {
    s.len() == 14
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.bytes()
            .rev()
            .enumerate()
            .map(|(i, digit)| u32::from(digit - b'0') * if i % 2 == 0 { 1 } else { 3 })
            .sum::<u32>()
            .is_multiple_of(10)
}

fn barcode_keys(s: &str) -> [Option<String>; 2] {
    let key = |symbology| {
        Barcode::new(symbology, s)
            .ok()
            .map(|code| code.gtin14().to_owned())
    };
    match s.len() {
        // An unlabeled eight-digit query may validate as two symbologies.
        // Return candidates for both exact keys rather than guessing one.
        8 => [key(Symbology::Ean8), key(Symbology::UpcE)],
        12 => [key(Symbology::UpcA), None],
        13 => [key(Symbology::Ean13), None],
        14 if valid_gtin14(s) => [Some(s.to_owned()), None],
        _ => [None, None],
    }
}

// Serde's derived structs otherwise also accept positional JSON arrays.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Map<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> de::Visitor<'de> for Map<T> {
            type Value = Object<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(de::value::MapAccessDeserializer::new(map)).map(Object)
            }
        }
        deserializer.deserialize_map(Map(PhantomData))
    }
}

fn records<'de, D: Deserializer<'de>, T: Deserialize<'de>, const MAX: usize>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    struct Records<T, const MAX: usize>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const MAX: usize> de::Visitor<'de> for Records<T, MAX> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "an array of at most {MAX} records")
        }

        fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut values = Vec::new();
            while values.len() < MAX {
                let Some(Object(value)) = seq.next_element()? else {
                    return Ok(values);
                };
                values.push(value);
            }
            if seq.next_element::<de::IgnoredAny>()?.is_some() {
                return Err(de::Error::invalid_length(MAX + 1, &self));
            }
            Ok(values)
        }
    }
    deserializer.deserialize_seq(Records::<T, MAX>(PhantomData))
}

#[cfg(test)]
mod tests;
