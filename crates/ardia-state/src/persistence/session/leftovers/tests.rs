use super::*;
use crate::persistence::lock_tests::locks;
use std::fs::File;
use std::process::{Command, Stdio};

const WHOLE: &str = r#"{"version":12,"tabs":[{"id":"t1","title":"caf\u00e9 é"}]}"#;

const ANOTHER_PROCESS: &str = "ARDIA_TEST_LEFTOVER_WRITER";

struct Folder {
    dir: tempfile::TempDir,
    now: SystemTime,
    ended: u32,
}

impl Folder {
    fn new() -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let ended = child.id();
        child.wait().unwrap();
        Folder {
            dir: tempfile::tempdir().unwrap(),
            now: SystemTime::now(),
            ended,
        }
    }

    fn put(&self, name: &str, bytes: &[u8], age: Duration) {
        let path = self.dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(self.now - age).unwrap();
    }

    fn left_by(&self, pid: u32, bytes: &[u8]) -> String {
        let name = format!(".session.json.{pid}.7.tmp");
        self.put(&name, bytes, ABANDONED_AFTER);
        name
    }

    fn after_cleanup(&self) -> Vec<String> {
        let data = DataDir::new(self.dir.path());
        data.remove_cut_short_leftovers(self.now);
        data.list("")
    }
}

#[test]
fn every_cut_short_leftover_goes_and_nothing_else() {
    let folder = Folder::new();
    folder.put(SESSION, b"{\"cut", ABANDONED_AFTER);
    let zeros = |text: &[u8]| [text, &[0; 512]].concat();
    for end in 0..WHOLE.len() {
        for bytes in [
            WHOLE.as_bytes()[..end].to_vec(),
            zeros(&WHOLE.as_bytes()[..end]),
        ] {
            folder.left_by(folder.ended, &bytes);
            assert_eq!(folder.after_cleanup(), [SESSION], "cut at {end}");
        }
    }
    for document in DOCUMENTS
        .map(str::to_owned)
        .into_iter()
        .chain([older_build_document()])
        .chain([DAILY_BACKUP, MIGRATION_BACKUP].map(|prefix| format!("{prefix}12.json")))
    {
        for role in ["", ".new", ".aside"] {
            let name = format!(".{document}{role}.{}.0.tmp", folder.ended);
            folder.put(&name, b"{", ABANDONED_AFTER);
            assert_eq!(folder.after_cleanup(), [SESSION], "{name}");
        }
    }
}

#[test]
fn a_whole_leftover_stays_and_so_does_one_that_only_looks_wrong() {
    let folder = Folder::new();
    let zeros = [WHOLE.as_bytes(), &[0; 512]].concat();
    for bytes in [WHOLE.as_bytes(), &zeros, b"{ not json", b"\xff\xfe"] {
        let name = folder.left_by(folder.ended, bytes);
        assert_eq!(folder.after_cleanup(), [name.as_str()]);
        assert_eq!(fs::read(folder.dir.path().join(name)).unwrap(), bytes);
    }
}

#[test]
fn a_leftover_that_can_t_be_read_stays() {
    let folder = Folder::new();
    for (lock, _) in locks() {
        let name = folder.left_by(folder.ended, b"{");
        let release = lock(&folder.dir.path().join(&name));
        assert_eq!(folder.after_cleanup(), [name]);
        release();
        assert!(folder.after_cleanup().is_empty());
    }
}

#[test]
fn a_leftover_that_may_still_be_written_stays() {
    let folder = Folder::new();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "persistence::session::leftovers::tests::another_process",
        ])
        .env(ANOTHER_PROCESS, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut left = vec![
        folder.left_by(std::process::id(), b"{"),
        folder.left_by(child.id(), b"{"),
    ];
    left.sort();
    assert_eq!(folder.after_cleanup(), left);
    drop(child.stdin.take());
    child.wait().unwrap();
    drop(child);
    assert_eq!(
        folder.after_cleanup(),
        [format!(".session.json.{}.7.tmp", std::process::id())]
    );

    let folder = Folder::new();
    let name = format!(".session.json.{}.7.tmp", folder.ended);
    folder.put(&name, b"{", ABANDONED_AFTER - Duration::from_secs(1));
    assert_eq!(folder.after_cleanup(), [name.as_str()]);
    let path = folder.dir.path().join(&name);
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(folder.now + ABANDONED_AFTER).unwrap();
    assert_eq!(folder.after_cleanup(), [name]);
}

#[test]
fn another_process() {
    if std::env::var_os(ANOTHER_PROCESS).is_some() {
        std::io::copy(&mut std::io::stdin(), &mut std::io::sink()).unwrap();
    }
}

#[test]
fn names_that_almost_match_folders_and_links_stay() {
    let folder = Folder::new();
    let pid = folder.ended;
    let root = folder.dir.path();
    let mut names = vec![
        format!("session.json.{pid}.7.tmp"),
        format!(".session.json.{pid}.7.tmp.bak"),
        format!(".session.json.{pid}.7"),
        format!(".session.json.{pid}.tmp"),
        format!(".session.json.+{pid}.7.tmp"),
        format!(".session.json.0{pid}.7.tmp"),
        format!(".session.json.{pid}.07.tmp"),
        format!(".session.json.old.{pid}.7.tmp"),
        format!(".session.json.new.aside.{pid}.7.tmp"),
        format!(".session-backup-.json.{pid}.7.tmp"),
        format!(".session-backup-x.json.{pid}.7.tmp"),
        format!(".notes.json.{pid}.7.tmp"),
        ".session.json.0.7.tmp".to_owned(),
        ".session.json.99999999999.7.tmp".to_owned(),
    ];
    for name in &names {
        folder.put(name, b"{", ABANDONED_AFTER);
    }
    let inside = format!(".session.json.{pid}.1.tmp");
    fs::create_dir(root.join(&inside)).unwrap();
    names.push(inside);
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("kept");
        fs::write(&target, b"{").unwrap();
        let old = File::options().write(true).open(&target).unwrap();
        old.set_modified(folder.now - 2 * ABANDONED_AFTER).unwrap();
        let link = format!(".session.json.{pid}.2.tmp");
        std::os::unix::fs::symlink(&target, root.join(&link)).unwrap();
        names.push(link);
        names.sort();
        assert_eq!(folder.after_cleanup(), names);
        assert!(target.exists());
    }
    names.sort();
    assert_eq!(folder.after_cleanup(), names);
}

#[test]
fn nothing_goes_once_the_folder_is_no_longer_ours() {
    let folder = Folder::new();
    let name = folder.left_by(folder.ended, b"{");
    let data = DataDir::new(folder.dir.path());
    assert!(data.fence().close(Duration::from_secs(1)));
    data.remove_cut_short_leftovers(folder.now);
    assert_eq!(data.list(""), [name]);
}

#[test]
fn the_first_save_of_a_launch_cleans_up() {
    let folder = Folder::new();
    let name = folder.left_by(folder.ended, b"{");
    let data = DataDir::new(folder.dir.path());
    let (store, _) = crate::BrowserStore::open(data.clone(), Default::default()).unwrap();
    assert_eq!(data.list("."), [name], "nothing is removed at launch");
    let action = crate::Action::OpenWindow {
        kind: crate::windows::WindowKind::Main,
        profile: None,
        url: None,
        frame: None,
    };
    store.dispatch(action).unwrap();
    assert!(store.flush(Duration::from_secs(10)));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !data.list(".").is_empty() {
        assert!(std::time::Instant::now() < deadline, "the leftover stayed");
        std::thread::sleep(Duration::from_millis(5));
    }
}
