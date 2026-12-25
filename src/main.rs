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

fn main() -> gtk::glib::ExitCode {
    let preferences = settings::Preferences::load();
    i18n::initialize(preferences.language.resolve());
    let app = gtk::Application::builder()
        .application_id("io.github.turingscreendesign.Editor")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE | gtk::gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    let prefs_activate = preferences.clone();
    app.connect_activate(move |app| ui::build(app, prefs_activate.clone(), None));
    app.connect_open(move |app, files, _| {
        let path = files.first().and_then(|file| file.path());
        ui::build(app, preferences.clone(), path.as_deref());
    });
    app.run()
}
