//! The running library: its index cache and its folder watch.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use craft_font_library::{LibraryService, Options, Replaced, Snapshot, Wake, WatchMode, cache};
use epaint_default_fonts::{HACK_REGULAR, UBUNTU_LIGHT};

use crate::{TempDir, edited, hack_id};

/// A library over `roots` that polls its folders often, with its wakes on the returned channel.
pub(crate) fn start(roots: Vec<PathBuf>, cache: Option<&Path>) -> (LibraryService, Receiver<()>) {
    let (send, wakes) = mpsc::channel();
    let wake: Wake = Arc::new(move || {
        let _ = send.send(());
    });
    let options =
        Options { cache: cache.map(Path::to_path_buf), watch: WatchMode::Poll, poll_every: Duration::from_millis(50), ..Options::default() };
    (LibraryService::start(roots, options, wake), wakes)
}

/// The first published snapshot that `done` accepts, waiting at most 20 s.
pub(crate) fn wait_for(library: &LibraryService, wakes: &Receiver<()>, done: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let snapshot = library.snapshot();
        if done(&snapshot) {
            return snapshot;
        }
        let left = deadline.checked_duration_since(Instant::now()).expect("timed out waiting for the library");
        if let Err(RecvTimeoutError::Disconnected) = wakes.recv_timeout(left) {
            panic!("the library's worker stopped");
        }
    }
}

pub(crate) fn has_hack(snapshot: &Snapshot) -> bool {
    snapshot.families.iter().any(|f| f.name.contains("Hack"))
}

#[test]
fn an_unusable_cache_is_read_again_and_written_anew() {
    let tmp = TempDir::new();
    tmp.write("fonts/Hack-Regular.ttf", HACK_REGULAR);
    let roots = vec![tmp.0.join("fonts")];
    let path = tmp.0.join("cache").join(cache::FILE_NAME);
    let run = || {
        let (library, wakes) = start(roots.clone(), Some(&path));
        wait_for(&library, &wakes, has_hack);
    };
    run();
    let good = std::fs::read(&path).expect("shutdown writes the cache");

    let mut corrupt = good.clone();
    *corrupt.last_mut().unwrap() ^= 0xff;
    let truncated = good[..good.len() / 2].to_vec();
    for bad in [corrupt, truncated] {
        std::fs::write(&path, &bad).unwrap();
        assert!(cache::read(&path).is_err());
        run();
        let index = cache::read(&path).expect("the cache is written again");
        assert!(index.files.iter().any(|f| !f.faces.is_empty()), "the fonts were read again");
    }
}

#[test]
fn a_font_copied_into_a_watched_folder_appears() {
    let tmp = TempDir::new();
    tmp.write("fonts/Ubuntu-Light.ttf", UBUNTU_LIGHT);
    let (library, wakes) = start(vec![tmp.0.join("fonts")], None);
    let first = wait_for(&library, &wakes, |s| !s.faces.is_empty());
    assert!(!has_hack(&first));

    tmp.write("fonts/more/Hack-Regular.ttf", HACK_REGULAR);
    let later = wait_for(&library, &wakes, has_hack);
    assert!(later.generation > first.generation);
}

#[test]
fn a_face_copied_over_an_emptied_file_replaces_the_old_one() {
    let tmp = TempDir::new();
    let path = tmp.write("fonts/Hack-Regular.ttf", HACK_REGULAR);
    let (library, wakes) = start(vec![tmp.0.join("fonts")], None);
    let old = hack_id(&wait_for(&library, &wakes, has_hack));

    // A slow copy over the file: it is published empty before the new face arrives.
    std::fs::write(&path, b"").unwrap();
    library.rescan();
    wait_for(&library, &wakes, |s| !has_hack(s));
    std::fs::write(&path, edited(HACK_REGULAR)).unwrap();
    library.rescan();
    let new = hack_id(&wait_for(&library, &wakes, has_hack));

    assert_ne!(old, new);
    assert!(library.pending_replaced().contains(&Replaced { old, new }));
}

#[test]
fn a_rescan_runs_until_a_deleted_font_has_left_the_library() {
    let tmp = TempDir::new();
    let path = tmp.write("fonts/sub/Hack-Regular.ttf", HACK_REGULAR);
    tmp.write("fonts/Ubuntu-Light.ttf", UBUNTU_LIGHT);
    // Polled rarely, so only the rescan sees the file go.
    let (send, wakes) = mpsc::channel();
    let wake: Wake = Arc::new(move || {
        let _ = send.send(());
    });
    let options = Options { watch: WatchMode::Poll, poll_every: Duration::from_secs(3600), ..Options::default() };
    let library = LibraryService::start(vec![tmp.0.join("fonts")], options, wake);
    wait_for(&library, &wakes, has_hack);
    assert!(!library.rescanning(), "no rescan runs before one is asked for");

    std::fs::remove_file(&path).unwrap();
    library.rescan();
    assert!(library.rescanning(), "a rescan runs as soon as it is asked for");
    let after = wait_for(&library, &wakes, |_| !library.rescanning());
    assert!(!has_hack(&after), "the deleted font is gone once the rescan ends");
    assert!(!after.faces.is_empty(), "the font still there stays");
}

#[test]
fn a_folder_inside_another_library_folder_lists_its_fonts_once() {
    let tmp = TempDir::new();
    tmp.write("fonts/sub/Hack-Regular.ttf", HACK_REGULAR);
    let found = craft_font_library::scan::walk(&[tmp.0.join("fonts"), tmp.0.join("fonts").join("sub")], false);
    assert_eq!(found.files.len(), 1, "one file, listed once: {:?}", found.files);
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_round_trips_through_the_cache() {
    use std::os::unix::ffi::OsStrExt;

    use craft_font_library::cache::{Index, PlacedFace};
    use craft_font_library::{FaceId, FileEntry, FileKey, Stamp};

    let tmp = TempDir::new();
    let font = Path::new(std::ffi::OsStr::from_bytes(b"/fonts/Hack-\xff.ttf")).to_path_buf();
    let stamp = Stamp { len: 1, modified: Some(2), platform: [3, 4, 5, 6] };
    let index = Index {
        files: vec![FileEntry { key: FileKey { path: font.clone(), stamp }, faces: Vec::new(), analyzed: true, check: None }],
        placed: vec![PlacedFace { path: font, index: 0, postscript_name: None, id: FaceId(7) }],
        ..Index::default()
    };
    let path = tmp.0.join(cache::FILE_NAME);
    cache::write(&path, &index).unwrap();
    assert_eq!(cache::read(&path).unwrap(), index);
}
