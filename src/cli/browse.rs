//! Parse read-only collection commands without opening the database.

use std::ffi::OsStr;

use clap::{Arg, Args, Subcommand, ValueEnum, builder::TypedValueParser, error::ErrorKind};

use crate::domain::{BottleStatus, CollectionQuery, CollectionSort, valid_text};

/// Read-only collection operations.
#[derive(Clone, Subcommand)]
pub enum Browse {
    /// List bottles on one collection page.
    List {
        /// Shared page, filter and output options.
        #[command(flatten)]
        options: BrowseOptions,
    },
    /// Search release names and brands for a literal substring.
    Search {
        /// Nonblank search term (up to 512 UTF-8 bytes).
        #[arg(value_name = "TERM", value_parser = BrowseText::<512>)]
        term: String,
        /// Shared page, filter and output options.
        #[command(flatten)]
        options: BrowseOptions,
    },
}

/// Common arguments for collection listing and searching.
#[derive(Clone, Args)]
pub struct BrowseOptions {
    /// One-based page number.
    #[arg(long, value_name = "N", default_value_t = CollectionQuery::default().page, value_parser = clap::value_parser!(u32).range(1..))]
    page: u32,
    /// Results per page (1–100).
    #[arg(long, value_name = "N", default_value_t = CollectionQuery::default().page_size, value_parser = clap::value_parser!(u16).range(1..=100))]
    page_size: u16,
    /// Result order (default: name).
    #[arg(long, value_enum)]
    sort: Option<Sort>,
    /// Match one current tag (ignoring surrounding whitespace and ASCII case; up to 64 UTF-8 bytes).
    #[arg(long, value_name = "TAG", value_parser = BrowseText::<64>)]
    tag: Option<String>,
    /// Match a whiskey type exactly, ignoring ASCII case (up to 512 UTF-8 bytes).
    #[arg(long = "type", value_name = "TYPE", value_parser = BrowseText::<512>)]
    kind: Option<String>,
    /// Match a storage location exactly, ignoring ASCII case (up to 512 UTF-8 bytes).
    #[arg(long, value_name = "LOCATION", value_parser = BrowseText::<512>)]
    location: Option<String>,
    /// Match a physical bottle state.
    #[arg(long, value_enum)]
    status: Option<Status>,
    /// Include archived bottles as well as active bottles.
    #[arg(long)]
    include_archived: bool,
    /// Print the page as JSON instead of text.
    #[arg(long)]
    json: bool,
}

impl Browse {
    /// Convert parsed arguments into the collection query and the `--json` switch.
    pub fn into_query(self) -> (CollectionQuery, bool) {
        let (search, options) = match self {
            Self::List { options } => (String::new(), options),
            Self::Search { term, options } => (term, options),
        };
        let query = CollectionQuery {
            search,
            bottle_id: None,
            kind: options.kind,
            location: options.location,
            tag: options.tag,
            status: options.status.map(BottleStatus::from),
            include_archived: options.include_archived,
            sort: options
                .sort
                .map_or_else(|| CollectionQuery::default().sort, CollectionSort::from),
            page: options.page,
            page_size: options.page_size,
        };
        (query, options.json)
    }
}

#[derive(Clone, ValueEnum)]
enum Sort {
    Name,
    PurchaseNewest,
    RemainingLeast,
}

impl From<Sort> for CollectionSort {
    fn from(sort: Sort) -> Self {
        match sort {
            Sort::Name => Self::Name,
            Sort::PurchaseNewest => Self::PurchaseNewest,
            Sort::RemainingLeast => Self::RemainingLeast,
        }
    }
}

#[derive(Clone, ValueEnum)]
enum Status {
    Sealed,
    Opened,
    Finished,
}

impl From<Status> for BottleStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::Sealed => Self::Sealed,
            Status::Opened => Self::Opened,
            Status::Finished => Self::Finished,
        }
    }
}

#[derive(Clone)]
pub(super) struct BrowseText<const MAX: usize>;

impl<const MAX: usize> TypedValueParser for BrowseText<MAX> {
    type Value = String;

    fn parse_ref(
        &self,
        command: &clap::Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<String, clap::Error> {
        if let Some(text) = value.to_str().filter(|text| valid_text(text, MAX)) {
            return Ok(text.to_owned());
        }
        // Clap's default value-validation diagnostic includes the rejected value.
        let field = arg.map_or_else(|| "filter".into(), ToString::to_string);
        Err(clap::Error::raw(
            ErrorKind::ValueValidation,
            format!("{field} requires nonblank UTF-8 text without NUL bytes (up to {MAX} bytes)"),
        )
        .format(&mut command.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::Browse;
    use crate::domain::{BottleStatus, CollectionQuery, CollectionSort};
    use clap::{Parser, Subcommand, error::ErrorKind};

    #[derive(Parser)]
    struct Harness {
        #[command(subcommand)]
        command: Command,
    }

    #[derive(Subcommand)]
    enum Command {
        Collection {
            #[command(subcommand)]
            command: Browse,
        },
    }

    fn parse(args: &[&str]) -> Result<(CollectionQuery, bool), clap::Error> {
        let Harness {
            command: Command::Collection { command },
        } = Harness::try_parse_from(
            ["caskhead", "collection"]
                .into_iter()
                .chain(args.iter().copied()),
        )?;
        Ok(command.into_query())
    }

    #[test]
    fn list_and_search_use_collection_query_defaults() {
        assert_eq!(
            parse(&["list"]).unwrap(),
            (CollectionQuery::default(), false)
        );
        assert_eq!(
            parse(&["search", "  Rare %_ Bottle  "]).unwrap(),
            (
                CollectionQuery {
                    search: "  Rare %_ Bottle  ".into(),
                    ..CollectionQuery::default()
                },
                false
            )
        );
    }

    #[test]
    fn list_and_search_share_all_browse_options() {
        let flags = [
            "--page",
            "2",
            "--page-size=100",
            "--sort",
            "purchase-newest",
            "--tag",
            "  Current Tag  ",
            "--type",
            "Single Malt",
            "--location",
            "Shelf A\nUpper",
            "--status",
            "opened",
            "--include-archived",
            "--json",
        ];
        for (command, search) in [
            (&["list"][..], ""),
            (&["search", "Rare %_ Bottle"], "Rare %_ Bottle"),
        ] {
            let args = [command, flags.as_slice()].concat();
            let (query, json) = parse(&args).unwrap();
            assert_eq!(
                query,
                CollectionQuery {
                    search: search.into(),
                    bottle_id: None,
                    kind: Some("Single Malt".into()),
                    location: Some("Shelf A\nUpper".into()),
                    tag: Some("  Current Tag  ".into()),
                    status: Some(BottleStatus::Opened),
                    include_archived: true,
                    sort: CollectionSort::PurchaseNewest,
                    page: 2,
                    page_size: 100,
                }
            );
            assert_eq!(query.validate(), Ok(()));
            assert!(json);
        }
    }

    #[test]
    fn accepts_other_sort_and_status_choices_and_paging_bounds() {
        for (sort, expected_sort, status, expected_status) in [
            ("name", CollectionSort::Name, "sealed", BottleStatus::Sealed),
            (
                "remaining-least",
                CollectionSort::RemainingLeast,
                "finished",
                BottleStatus::Finished,
            ),
        ] {
            let (query, json) = parse(&[
                "list",
                "--sort",
                sort,
                "--status",
                status,
                "--page",
                "4294967295",
                "--page-size",
                "1",
            ])
            .unwrap();
            assert_eq!(query.sort, expected_sort);
            assert_eq!(query.status, Some(expected_status));
            assert_eq!(query.page, u32::MAX);
            assert_eq!(query.page_size, 1);
            assert!(!json);
        }
    }

    #[test]
    fn requires_exactly_one_nonblank_search_term_and_no_list_term() {
        assert_eq!(
            parse(&["search"]).unwrap_err().kind(),
            ErrorKind::MissingRequiredArgument
        );
        for term in ["", " \t\u{2003}"] {
            assert_eq!(
                parse(&["search", term]).unwrap_err().kind(),
                ErrorKind::ValueValidation
            );
        }
        for args in [&["list", "term"][..], &["search", "one", "two"]] {
            assert_eq!(parse(args).unwrap_err().kind(), ErrorKind::UnknownArgument);
        }
    }

    #[test]
    fn rejects_invalid_options_on_both_commands() {
        for command in [&["list"][..], &["search", "term"]] {
            for flag in [
                "--page=0",
                "--page=-1",
                "--page=4294967296",
                "--page=next",
                "--page-size=0",
                "--page-size=101",
                "--page-size=all",
                "--sort=newest",
                "--status=archived",
                "--include-archived=false",
                "--json=false",
            ] {
                assert!(
                    parse(&[command, &[flag]].concat()).is_err(),
                    "accepted {command:?} {flag}"
                );
            }
            assert_eq!(
                parse(&[command, &["--page=1", "--page=2"]].concat())
                    .unwrap_err()
                    .kind(),
                ErrorKind::ArgumentConflict
            );
        }
    }

    #[test]
    fn invalid_browse_text_is_not_echoed() {
        let private = "SENSITIVE NOT FOR DIAGNOSTICS".repeat(3);
        let error = parse(&["list", "--tag", &private]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ValueValidation);
        let diagnostic = error.to_string();
        assert!(diagnostic.contains("--tag"));
        assert!(!diagnostic.contains("SENSITIVE"));
    }

    #[test]
    fn applies_domain_text_limits_in_utf8_bytes() {
        for (args, max_bytes) in [
            (&["search"][..], 512),
            (&["list", "--tag"], 64),
            (&["list", "--type"], 512),
            (&["list", "--location"], 512),
        ] {
            let max = "é".repeat(max_bytes / 2);
            let (query, _) = parse(&[args, &[&max]].concat()).unwrap();
            assert_eq!(query.validate(), Ok(()));
            let too_long = format!("{max}é");
            for invalid in [too_long.as_str(), "", " \n\t", "a\0b"] {
                assert_eq!(
                    parse(&[args, &[invalid]].concat()).unwrap_err().kind(),
                    ErrorKind::ValueValidation,
                    "{args:?} accepted {invalid:?}"
                );
            }
        }
    }
}
