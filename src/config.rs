//! Data location policy. Resolving a path does not access the filesystem.

use std::path::PathBuf;

/// Select `--data-dir`, then `CASKHEAD_DATA_DIR`, then the OS local data base
/// with `caskhead` appended. An empty override is an error, not a fallback.
///
/// ```
/// use caskhead::config::data_dir;
/// let path = data_dir(Some("./data".into()), None, None).unwrap();
/// assert_eq!(path, std::path::Path::new("./data"));
/// ```
pub fn data_dir(
    cli: Option<PathBuf>,
    env: Option<PathBuf>,
    os_base: Option<PathBuf>,
) -> Result<PathBuf, &'static str> {
    let base = cli.or(env);
    let path = match base {
        Some(path) => path,
        None => os_base
            .filter(|path| !path.as_os_str().is_empty())
            .ok_or("cannot find local data directory; pass --data-dir")?
            .join("caskhead"),
    };
    if path.as_os_str().is_empty() {
        return Err("data directory must not be empty");
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_directory_precedence() {
        let cli = Some(PathBuf::from("chosen"));
        let env = Some(PathBuf::from("environment"));
        let os = Some(PathBuf::from("local"));
        assert_eq!(
            data_dir(cli, env.clone(), os.clone()).unwrap(),
            PathBuf::from("chosen")
        );
        assert_eq!(
            data_dir(None, env, os.clone()).unwrap(),
            PathBuf::from("environment")
        );
        assert_eq!(
            data_dir(None, None, os).unwrap(),
            PathBuf::from("local").join("caskhead")
        );
    }

    #[test]
    fn no_silent_fallback() {
        assert!(data_dir(None, None, None).is_err());
        assert!(data_dir(None, None, Some(PathBuf::new())).is_err());
        assert!(data_dir(Some(PathBuf::new()), Some("fallback".into()), None).is_err());
        assert!(data_dir(None, Some(PathBuf::new()), Some("local".into())).is_err());
    }
}
