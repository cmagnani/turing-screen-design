mod appearance;
mod export;
mod i18n;
mod metric;
mod palette;
mod project;
mod python_bridge;
mod render;
mod sensors;
mod settings;
mod templates;
mod theme;
mod theme_import;
mod ui;
mod updates;

use gtk::prelude::*;

/// Loads preferences, initializes localization, and launches the GTK application.
fn main() -> gtk::glib::ExitCode {
    let preferences = settings::Preferences::load();
    i18n::initialize(preferences.language.resolve());
    // Choice: allow multiple instances and handle file paths opened from the command line.
    let app = gtk::Application::builder()
        .application_id("io.github.turingscreendesign.Editor")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE | gtk::gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    let prefs_activate = preferences.clone();
    app.connect_activate(move |app| ui::build(app, prefs_activate.clone(), None));
    app.connect_open(move |app, files, _| {
        // Choice: open only the first provided file path when multiple files are passed.
        let path = files.first().and_then(|file| file.path());
        ui::build(app, preferences.clone(), path.as_deref());
    });
    app.run()
}
