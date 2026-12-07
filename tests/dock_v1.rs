//! Headless pipeline test: fixture .desktop dir -> dock.crush -> HTML ->
//! headless layout -> hit-test click -> launch argv.
//!
//! The windowed run cannot be tested here (the VM is headless); this covers
//! everything up to the window: the script, the HTML it builds, the layout,
//! and the click-to-app resolution the host uses to spawn Exec.

use dock::{icon_center, load_dock, resolve_click, DOCK_WIDTH};
use noonoo_geometry::{Point, Size};
use std::path::PathBuf;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/apps")
}

fn firefox_argv() -> Vec<String> {
    vec!["/usr/bin/firefox".to_string()]
}

fn files_argv() -> Vec<String> {
    vec!["/usr/bin/nautilus".to_string()]
}

#[test]
fn script_builds_html_and_app_map() {
    let data = load_dock(&fixture_dir()).expect("load_dock");
    assert!(data.html.contains("Firefox"), "html names Firefox");
    assert!(data.html.contains("Files"), "html names Files");
    assert!(
        data.html.contains("arniko-btn"),
        "html uses arniko buttons: {}",
        &data.html[..data.html.len().min(400)]
    );
    assert!(
        data.html.contains("data-app=\"firefox.desktop\""),
        "firefox item is tagged with its id"
    );
    assert!(
        !data.html.contains("broken"),
        "app without Exec is not in the html"
    );
    assert!(
        !data.html.contains("NotAnApp"),
        "non-.desktop file is not in the html"
    );
    assert_eq!(
        data.argv_for("firefox.desktop"),
        Some(firefox_argv().as_slice()),
        "firefox argv drops the %u field code"
    );
    assert_eq!(
        data.argv_for("files.desktop"),
        Some(files_argv().as_slice())
    );
    assert_eq!(data.argv_for("broken.desktop"), None);
    assert_eq!(data.argv_for("notes.txt"), None);
}

#[test]
fn click_on_icon_resolves_launch_argv() {
    let data = load_dock(&fixture_dir()).expect("load_dock");
    let viewport = Size::new(DOCK_WIDTH, 64.0);
    for (id, argv) in [
        ("firefox.desktop", firefox_argv()),
        ("files.desktop", files_argv()),
    ] {
        let center = icon_center(&data.html, viewport, id)
            .unwrap_or_else(|| panic!("{id} icon has a center"));
        assert_eq!(
            resolve_click(&data.html, viewport, center),
            Some(id.to_string()),
            "click at the {id} icon center resolves to {id}"
        );
        assert_eq!(
            data.argv_for(id),
            Some(argv.as_slice()),
            "resolved launch argv equals the fixture Exec for {id}"
        );
    }
    // The two icons are laid out apart, not stacked on one point.
    let firefox = icon_center(&data.html, viewport, "firefox.desktop").unwrap();
    let files = icon_center(&data.html, viewport, "files.desktop").unwrap();
    assert!(
        (firefox.x - files.x).abs() > 10.0,
        "icons are distinct: firefox {firefox:?} files {files:?}"
    );
    // Empty space (the dock's padding) resolves to no app.
    assert_eq!(
        resolve_click(&data.html, viewport, Point::new(2.0, 2.0)),
        None,
        "click on padding resolves to nothing"
    );
}
