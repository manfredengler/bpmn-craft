//! Earlier versions of a diagram file, kept on request in `.bpmn-craft-history/<file name>/`
//! beside it, one copy per save, named by the UTC time it was replaced.

use anyhow::Result;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Folder holding the versions of `path`.
pub fn dir(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    parent.join(".bpmn-craft-history").join(path.file_name().unwrap_or_default())
}

/// Copies the file at `path`, as it is now, into its history. Nothing to keep if it does not
/// exist yet. Returns the copy.
pub fn keep(path: &Path) -> Result<Option<PathBuf>> {
    if !path.is_file() {
        return Ok(None);
    }
    let dir = dir(path);
    std::fs::create_dir_all(&dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let stamp = stamp(SystemTime::now());
    let mut dest = dir.join(format!("{stamp} {name}"));
    for i in 2.. {
        if !dest.exists() {
            break;
        }
        dest = dir.join(format!("{stamp}-{i} {name}"));
    }
    std::fs::copy(path, &dest)?;
    Ok(Some(dest))
}

/// The kept versions of `path`, newest first.
pub fn list(path: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        std::fs::read_dir(dir(path)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    v.sort();
    v.reverse();
    v
}

/// `2026-12-18 09.05.07`: sorts by time, and is a valid file name everywhere.
fn stamp(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}.{:02}.{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stamps_are_utc_dates() {
        assert_eq!(stamp(UNIX_EPOCH), "1970-01-01 00.00.00");
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(1_798_588_800 + 3_723)), "2026-12-30 01.02.03");
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(951_782_400)), "2000-02-29 00.00.00");
    }

    #[test]
    fn keeps_each_replaced_version_newest_first() {
        let dir = std::env::temp_dir().join(format!("bpmn-craft-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("p.bpmn");
        assert!(keep(&f).unwrap().is_none(), "nothing to keep before the first save");
        for v in ["uno", "dos", "tres"] {
            std::fs::write(&f, v).unwrap();
            keep(&f).unwrap().unwrap();
        }
        let got: Vec<String> = list(&f).iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
        assert_eq!(got, ["tres", "dos", "uno"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
