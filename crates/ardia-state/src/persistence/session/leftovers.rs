use super::{
    DAILY_BACKUP, MIGRATION_BACKUP, RECOVERY_SESSION, SESSION, backup_seq, older_build_document,
};
use crate::air_traffic;
use crate::omnibox::typed_redirects;
use crate::persistence::documents::{BOOKMARKS_CACHE, DOWNLOADS, PINS_BACKUP};
use crate::persistence::{DataDir, Limits, platform};
use serde::de::IgnoredAny;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

#[cfg(test)]
mod tests;

const ABANDONED_AFTER: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_BYTES: u64 = 2 * Limits::SESSION.max_bytes as u64;
const DOCUMENTS: [&str; 7] = [
    SESSION,
    RECOVERY_SESSION,
    DOWNLOADS,
    BOOKMARKS_CACHE,
    PINS_BACKUP,
    air_traffic::DOCUMENT,
    typed_redirects::DOCUMENT,
];

pub(crate) fn clean_up_in_background(dir: DataDir) {
    let work = move || dir.remove_cut_short_leftovers(SystemTime::now());
    let _ = std::thread::Builder::new()
        .name("ardia-state-leftovers".into())
        .spawn(ardia_platform::scheduling::background(work));
}

fn is_saved_document(name: &str) -> bool {
    DOCUMENTS.contains(&name)
        || name == older_build_document()
        || [DAILY_BACKUP, MIGRATION_BACKUP]
            .iter()
            .any(|prefix| backup_seq(prefix, name).is_some())
}

fn writer_of(name: &str) -> Option<u32> {
    let (rest, number) = name
        .strip_prefix('.')?
        .strip_suffix(".tmp")?
        .rsplit_once('.')?;
    let (rest, pid) = rest.rsplit_once('.')?;
    let number: u64 = number.parse().ok()?;
    let pid: u32 = pid.parse().ok()?;
    let document = rest
        .strip_suffix(".new")
        .or_else(|| rest.strip_suffix(".aside"))
        .unwrap_or(rest);
    let exact = name == format!(".{rest}.{pid}.{number}.tmp");
    (exact && is_saved_document(document)).then_some(pid)
}

fn is_old_file(path: &Path, now: SystemTime) -> bool {
    fs::symlink_metadata(path).is_ok_and(|about| {
        let age = about
            .modified()
            .ok()
            .and_then(|at| now.duration_since(at).ok());
        about.is_file() && about.len() <= MAX_BYTES && age.is_some_and(|age| age >= ABANDONED_AFTER)
    })
}

pub(crate) fn is_cut_short(bytes: &[u8]) -> bool {
    let written = memchr::memchr(0, bytes).map_or(bytes, |end| &bytes[..end]);
    serde_json::from_slice::<IgnoredAny>(written).is_err_and(|problem| problem.is_eof())
}

impl DataDir {
    fn remove_cut_short_leftovers(&self, now: SystemTime) {
        for name in self.list(".") {
            let path = self.root.join(&name);
            if writer_of(&name).is_some_and(|pid| !platform::may_be_running(pid))
                && is_old_file(&path, now)
                && fs::read(&path).is_ok_and(|bytes| is_cut_short(&bytes))
            {
                let _ = self.fence.commit(|| fs::remove_file(&path));
            }
        }
    }
}
