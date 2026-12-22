use std::fs::File;
use std::io;
use std::path::Path;

pub(super) fn settle(file: &File, to: &Path, _root: &Path) -> io::Result<()> {
    super::sync_file(file, to)
}
