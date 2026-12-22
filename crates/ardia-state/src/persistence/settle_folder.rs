use std::fs::File;
use std::io;
use std::path::Path;

pub(super) fn settle(_file: &File, _to: &Path, root: &Path) -> io::Result<()> {
    super::sync_dir(root)
}
