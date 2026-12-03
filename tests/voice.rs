//! The human voice, aloud. Ignored: it makes sound for some seconds and needs the voice files next to the test
//! program (copy assets/voice to target/release/deps/voice).
//! Run: cargo test --release --test voice -- --ignored --nocapture
#![cfg(windows)]
use gloss::voice;
use std::thread::sleep;
use std::time::Duration;

#[test]
#[ignore = "makes sound; needs the voice files next to the test program"]
fn a_new_text_cuts_the_one_that_plays_and_a_hush_stops_it() {
    assert!(voice::say("The first sentence is long, so that it is still being spoken when the second one comes to cut it."), "the voice files are not next to the test program");
    sleep(Duration::from_millis(2500));
    assert!(voice::say("This is the second sentence, and it is cut by a hush."), "the voice stopped: {:?}", voice::fault());
    sleep(Duration::from_millis(2500));
    voice::hush();
    sleep(Duration::from_millis(500));
    assert_eq!(voice::fault(), None);
    // The thread that speaks is still there: it takes a third text, and stops it.
    assert!(voice::say("A third text."));
    voice::hush();
    sleep(Duration::from_millis(500));
    assert_eq!(voice::fault(), None);
}
