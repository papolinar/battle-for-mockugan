//! Checks on the Godot project files that no Rust code covers: the web build ships with
//! a loading screen, without dev defaults, single-threaded (REQ-DEP-02, REQ-DEP-03), and
//! the layout scales with touch input wired (REQ-UI-06).

const SETTINGS: &str = include_str!("../../../godot/scripts/settings.gd");
const PROJECT: &str = include_str!("../../../godot/project.godot");
const PRESETS: &str = include_str!("../../../godot/export_presets.cfg");
const BOARD: &str = include_str!("../../../godot/scripts/board.gd");
const MAIN: &str = include_str!("../../../godot/scripts/main.gd");
const PAGES: &str = include_str!("../../../.github/workflows/pages.yml");

#[test]
fn test_req_dep_02_web_build_has_a_loading_screen() {
    assert!(PROJECT.contains("boot_splash/image=\"res://art/splash.png\""));
    assert!(PRESETS.contains("html/head_include="));
    assert!(PRESETS.contains("loading-note"));
}

#[test]
fn test_req_dep_03_dev_mode_is_off_by_default() {
    assert!(
        SETTINGS.contains("var dev_mode := false"),
        "settings.gd must start with dev mode off"
    );
}

#[test]
fn test_req_dep_03_web_export_is_single_threaded_release() {
    assert!(PRESETS.contains("variant/thread_support=false"));
    assert!(PAGES.contains("scripts/build-web.sh release"));
    assert!(PAGES.contains("path: godot/build/web"));
}

#[test]
fn test_req_ui_06_layout_scales_and_takes_touch() {
    for setting in [
        "window/size/viewport_width=1280",
        "window/size/viewport_height=720",
        "window/stretch/mode=\"canvas_items\"",
        "window/stretch/aspect=\"expand\"",
    ] {
        assert!(PROJECT.contains(setting), "{setting}");
    }
    assert!(BOARD.contains("InputEventScreenDrag"), "two-finger pinch");
    assert!(MAIN.contains("Turn your device sideways"), "portrait hint");
}
