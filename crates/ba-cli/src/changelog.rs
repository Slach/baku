//! Offline release notes shared by `ba changelog` and the signed updater.
use crate::{args::Globals, error::CliError, output};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::json;

const CURRENT: &str = env!("BA_BUILD_VERSION");
const ENTRIES: &[Entry] = include!(concat!(env!("OUT_DIR"), "/changelog.rs"));

#[derive(Deserialize, Serialize)]
pub(crate) struct Entry<T = &'static str> {
    pub version: T,
    pub markdown: T,
}

fn versions() -> Vec<&'static str> {
    ENTRIES.iter().map(|entry| entry.version).collect()
}

pub(crate) fn parse_version(raw: &str) -> Result<Version, CliError> {
    Version::parse(raw.strip_prefix('v').unwrap_or(raw)).map_err(|_| {
        CliError::validation(format!(
            "Invalid version '{raw}'. Available versions: {}",
            versions().join(", ")
        ))
    })
}

// Entries are sorted at build time, so every selection is a contiguous slice.
pub(crate) fn since(previous: &Version) -> &'static [Entry] {
    let end = ENTRIES.partition_point(|entry| {
        Version::parse(entry.version)
            .unwrap()
            .cmp_precedence(previous)
            .is_gt()
    });
    &ENTRIES[..end]
}

fn select(args: &[String]) -> Result<&'static [Entry], CliError> {
    let mut flags = args.iter().filter(|a| *a != "--json").map(String::as_str);
    let selection = match flags.next() {
        None => {
            let current = ENTRIES
                .iter()
                .find(|e| !CURRENT.starts_with("0.0.0-dev-") && e.version == CURRENT);
            std::slice::from_ref(current.unwrap_or(&ENTRIES[0]))
        }
        Some("--list") => &[],
        Some("--all") => ENTRIES,
        Some(flag @ ("--version" | "--since" | "--check")) => {
            let raw = flags
                .next()
                .ok_or_else(|| CliError::validation(format!("{flag} needs a version")))?;
            let version = parse_version(raw)?;
            if flag == "--since" {
                since(&version)
            } else {
                let version = version.to_string();
                let exact = ENTRIES
                    .iter()
                    .find(|e| e.version == version)
                    .ok_or_else(|| {
                        let reason = if flag == "--check" {
                            format!("Missing changelog/{version}.md in this build")
                        } else {
                            format!("Unknown version '{raw}'")
                        };
                        CliError::validation(format!(
                            "{reason}. Available versions: {}",
                            versions().join(", ")
                        ))
                    })?;
                std::slice::from_ref(exact)
            }
        }
        Some(other) => {
            return Err(CliError::validation(format!(
                "Unknown changelog option: {other}"
            )));
        }
    };
    if flags.next().is_some() {
        return Err(CliError::validation(
            "Choose one of --since, --version, --check, --all or --list",
        ));
    }
    Ok(selection)
}

pub fn run(globals: &Globals, args: &[String]) -> i32 {
    let entries = match select(args) {
        Ok(entries) => entries,
        Err(error) => {
            let error = error.with_hint("Run ba changelog --help.");
            output::print_error(&error, globals.pretty);
            return error.exit;
        }
    };
    if args.iter().any(|a| a == "--json") {
        output::print_json(
            &json!({"current": CURRENT, "versions": versions(), "entries": entries}),
            globals.pretty,
        );
    } else if args.iter().any(|a| a == "--check") {
        output::print_text(&format!("changelog/{}.md: OK\n", entries[0].version));
    } else if args.iter().any(|a| a == "--list") {
        output::print_text(&format!("{}\n", versions().join("\n")));
    } else {
        for (index, entry) in entries.iter().enumerate() {
            if index > 0 {
                output::print_text("\n");
            }
            output::print_text(entry.markdown);
            if !entry.markdown.ends_with('\n') {
                output::print_text("\n");
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_notes_are_nonempty_and_newest_first() {
        assert!(!ENTRIES.is_empty());
        let versions: Vec<_> = ENTRIES
            .iter()
            .map(|entry| {
                assert!(!entry.markdown.trim().is_empty());
                Version::parse(entry.version).unwrap()
            })
            .collect();
        assert!(versions.windows(2).all(|pair| pair[0] > pair[1]));
    }
}
