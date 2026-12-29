use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::{
    Icon, create_modal_window, icon, label, modal_button, modal_close_button, modal_footer,
    wrapping_label,
};
use crate::i18n::tr;
use crate::updates::{self, UpdateState};

type UpdateListener = Box<dyn Fn(&UpdateState) -> bool>;

pub(super) struct UpdateMonitor {
    state: RefCell<UpdateState>,
    in_flight: Cell<bool>,
    listeners: RefCell<Vec<UpdateListener>>,
}

impl UpdateMonitor {
    /// Creates a new shared `UpdateMonitor` starting in `UpdateState::Checking` with no active request or listeners.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            state: RefCell::new(UpdateState::Checking),
            in_flight: Cell::new(false),
            listeners: RefCell::new(Vec::new()),
        })
    }

    /// Returns a clone of the monitor's current `UpdateState`.
    pub fn state(&self) -> UpdateState {
        self.state.borrow().clone()
    }

    /// Calls `listener` immediately with the current state and keeps it subscribed while it returns `true`.
    /// - `listener`: callback notified on each `UpdateState` change until it returns `false`.
    pub fn subscribe(&self, listener: impl Fn(&UpdateState) -> bool + 'static) {
        let current = self.state();
        // Store the listener only if it reports that its UI targets are still alive.
        if listener(&current) {
            self.listeners.borrow_mut().push(Box::new(listener));
        }
    }

    /// Broadcasts `state` to all registered listeners on `self` and drops any that return `false`.
    /// - `state`: latest `UpdateState` sent to subscribers.
    fn notify(&self, state: &UpdateState) {
        // Choice: take the listener list temporarily so callbacks do not hold a RefCell borrow.
        let mut listeners = std::mem::take(&mut *self.listeners.borrow_mut());
        // Retain only listeners that still want future notifications.
        listeners.retain(|listener| listener(state));
        self.listeners.borrow_mut().extend(listeners);
    }

    /// Starts an asynchronous release check on the `Rc` monitor unless one is already running.
    pub fn refresh(self: &Rc<Self>) {
        // Skip starting a duplicate network check while a request is already in flight.
        if self.in_flight.get() {
            return;
        }
        self.in_flight.set(true);
        let checking = UpdateState::Checking;
        *self.state.borrow_mut() = checking.clone();
        self.notify(&checking);

        let monitor = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            // Choice: run the blocking network fetch on a background thread pool to keep the UI responsive.
            let result = gio::spawn_blocking(updates::fetch_latest_release)
                .await
                .unwrap_or_else(|_| Err("Update check task cancelled".into()));
            let next_state = match result {
                // Store the fetched release when the request succeeds.
                Ok(release) => UpdateState::Checked(release),
                // Store the error message when the check fails or is cancelled.
                Err(error) => UpdateState::Failed(error),
            };
            monitor.in_flight.set(false);
            *monitor.state.borrow_mut() = next_state.clone();
            monitor.notify(&next_state);
        });
    }
}

/// Builds the About button and dismissible update banner bound to `monitor`.
/// - `window`: parent application window that owns the modal About dialog.
/// - `monitor`: shared `UpdateMonitor` driving the update dot, tooltip, and banner.
pub(super) fn build_controls(
    window: &gtk::ApplicationWindow,
    monitor: &Rc<UpdateMonitor>,
) -> (gtk::Button, gtk::Box) {
    let about_button = gtk::Button::new();
    about_button.add_css_class("project-control");
    about_button.add_css_class("about-button");
    let button_content = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    button_content.set_halign(gtk::Align::Center);
    button_content.append(&icon(Icon::Info, 16));
    let update_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    update_dot.add_css_class("update-dot");
    update_dot.set_valign(gtk::Align::Center);
    update_dot.set_visible(false);
    button_content.append(&update_dot);
    about_button.set_child(Some(&button_content));
    about_button.set_tooltip_text(Some(tr!(About)));

    let owner = window.downgrade();
    let monitor_click = Rc::clone(monitor);
    about_button.connect_clicked(move |_| {
        // Open the dialog only if the parent window is still alive.
        if let Some(window) = owner.upgrade() {
            show(&window, &monitor_click);
        }
    });

    let update_banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    update_banner.add_css_class("update-banner");
    update_banner.set_visible(false);
    let banner_icon = icon(Icon::Update, 16);
    banner_icon.add_css_class("section-icon");
    update_banner.append(&banner_icon);
    let banner_label = label("", "update-banner-text");
    banner_label.set_hexpand(true);
    banner_label.set_xalign(0.0);
    banner_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    update_banner.append(&banner_label);
    let banner_link = gtk::LinkButton::with_label(updates::RELEASES_URL, tr!(ViewRelease));
    banner_link.add_css_class("project-control");
    banner_link.add_css_class("export-target");
    update_banner.append(&banner_link);
    let dismiss_button = gtk::Button::new();
    dismiss_button.add_css_class("project-control");
    dismiss_button.add_css_class("update-banner-close");
    dismiss_button.set_child(Some(&icon(Icon::Close, 14)));
    dismiss_button.set_tooltip_text(Some(tr!(Dismiss)));
    update_banner.append(&dismiss_button);

    // Choice: track the dismissed release tag so dismissing hides only the current version.
    let dismissed_tag: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    {
        let banner = update_banner.downgrade();
        let dismissed = Rc::clone(&dismissed_tag);
        let monitor_dismiss = Rc::clone(monitor);
        dismiss_button.connect_clicked(move |_| {
            // Remember the currently advertised update tag before hiding the banner.
            if let Some(release) = monitor_dismiss.state().available_update() {
                *dismissed.borrow_mut() = Some(release.tag.clone());
            }
            // Hide the banner if it has not been destroyed.
            if let Some(banner) = banner.upgrade() {
                banner.set_visible(false);
            }
        });
    }

    // Choice: keep weak references so the listener unsubscribes automatically once widgets are dropped.
    let button_ref = about_button.downgrade();
    let dot_ref = update_dot.downgrade();
    let banner_ref = update_banner.downgrade();
    let label_ref = banner_label.downgrade();
    let link_ref = banner_link.downgrade();
    monitor.subscribe(move |state| {
        // Unsubscribe if any bound control widget has been destroyed.
        let (Some(button), Some(dot), Some(banner), Some(banner_label), Some(banner_link)) = (
            button_ref.upgrade(),
            dot_ref.upgrade(),
            banner_ref.upgrade(),
            label_ref.upgrade(),
            link_ref.upgrade(),
        ) else {
            return false;
        };
        // Highlight the button and show the banner when a newer release is available.
        if let Some(release) = state.available_update() {
            dot.set_visible(true);
            button.add_css_class("update-available");
            button.set_tooltip_text(Some(&tr!(AboutUpdateTooltip, version = release.tag)));
            banner_label.set_label(&tr!(UpdateAvailableBanner, version = release.tag));
            banner_link.set_uri(&release.url);
            let is_dismissed = dismissed_tag.borrow().as_deref() == Some(release.tag.as_str());
            banner.set_visible(!is_dismissed);
        } else {
            // Reset indicators and hide the banner when no update is available.
            dot.set_visible(false);
            button.remove_css_class("update-available");
            button.set_tooltip_text(Some(tr!(About)));
            banner.set_visible(false);
        }
        true
    });

    (about_button, update_banner)
}

/// Opens the modal About dialog for `window` and subscribes its status fields to `monitor`.
/// - `window`: parent application window that owns the modal dialog.
/// - `monitor`: shared `UpdateMonitor` supplying release check status and refresh actions.
pub(super) fn show(window: &gtk::ApplicationWindow, monitor: &Rc<UpdateMonitor>) {
    // Choice: retry automatically when reopening the dialog after a previous failure.
    if matches!(monitor.state(), UpdateState::Failed(_)) {
        monitor.refresh();
    }

    // Choice: use a fixed 470 px non-resizable modal width for compact, predictable layout.
    let dialog = create_modal_window(window, tr!(AboutTitle), 470, false, true);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // 1. Header
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    header.add_css_class("modal-header");
    header.set_valign(gtk::Align::Center);
    let mark = icon(Icon::Display, 28);
    mark.add_css_class("brand-icon");
    mark.add_css_class("about-icon");
    mark.set_valign(gtk::Align::Center);
    header.append(&mark);
    let heading = gtk::Box::new(gtk::Orientation::Vertical, 4);
    heading.set_hexpand(true);
    let app_title = label(updates::APP_NAME, "about-title");
    app_title.set_xalign(0.0);
    let description = wrapping_label(tr!(AboutDescription), "secondary");
    description.set_max_width_chars(44);
    description.set_xalign(0.0);
    heading.append(&app_title);
    heading.append(&description);
    header.append(&heading);
    header.append(&modal_close_button(&dialog));
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&header));
    root.append(&handle);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(20);
    content.set_margin_end(20);

    // 2. Update alert card
    let alert_box = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    alert_box.add_css_class("about-update-alert");
    alert_box.set_visible(false);
    let alert_icon = icon(Icon::Update, 20);
    alert_icon.add_css_class("section-icon");
    alert_icon.set_valign(gtk::Align::Center);
    alert_box.append(&alert_icon);
    let alert_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    alert_text.set_hexpand(true);
    let alert_title = label("", "section-title");
    alert_title.set_xalign(0.0);
    let alert_detail = wrapping_label("", "secondary");
    alert_detail.set_max_width_chars(34);
    alert_detail.set_xalign(0.0);
    alert_text.append(&alert_title);
    alert_text.append(&alert_detail);
    alert_box.append(&alert_text);
    let alert_link = gtk::LinkButton::with_label(updates::RELEASES_URL, tr!(ViewRelease));
    alert_link.add_css_class("project-control");
    alert_link.add_css_class("export-target");
    alert_link.set_valign(gtk::Align::Center);
    alert_box.append(&alert_link);
    content.append(&alert_box);

    // 3. Info card
    let card = gtk::Grid::builder()
        .column_spacing(16)
        .row_spacing(10)
        .build();
    card.add_css_class("about-card");

    let installed_key = label(tr!(InstalledVersion), "section-title");
    installed_key.set_xalign(0.0);
    let installed_value = label(&updates::current_tag(), "about-value");
    installed_value.set_xalign(0.0);
    installed_value.set_selectable(true);
    card.attach(&installed_key, 0, 0, 1, 1);
    card.attach(&installed_value, 1, 0, 1, 1);

    let github_key = label(tr!(GitHubVersion), "section-title");
    github_key.set_xalign(0.0);
    let github_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    github_row.set_hexpand(true);
    let github_version_label = label("", "about-value");
    github_version_label.set_hexpand(true);
    github_version_label.set_xalign(0.0);
    github_version_label.set_selectable(true);
    let refresh_button = gtk::Button::new();
    refresh_button.add_css_class("project-control");
    refresh_button.add_css_class("about-refresh");
    refresh_button.set_child(Some(&icon(Icon::Refresh, 14)));
    refresh_button.set_tooltip_text(Some(tr!(CheckForUpdates)));
    let monitor_refresh = Rc::clone(monitor);
    refresh_button.connect_clicked(move |_| monitor_refresh.refresh());
    github_row.append(&github_version_label);
    github_row.append(&refresh_button);
    card.attach(&github_key, 0, 1, 1, 1);
    card.attach(&github_row, 1, 1, 1, 1);

    let repo_key = label(tr!(GitHubRepository), "section-title");
    repo_key.set_xalign(0.0);
    let repo_link =
        gtk::LinkButton::with_label(updates::REPOSITORY_URL, updates::REPOSITORY_SLUG);
    repo_link.add_css_class("about-link");
    repo_link.set_halign(gtk::Align::Start);
    repo_link.set_tooltip_text(Some(updates::REPOSITORY_URL));
    card.attach(&repo_key, 0, 2, 1, 1);
    card.attach(&repo_link, 1, 2, 1, 1);

    let compat_key = label(tr!(Compatibility), "section-title");
    compat_key.set_xalign(0.0);
    let compat_value = label(updates::COMPATIBILITY_TARGET, "secondary");
    compat_value.set_xalign(0.0);
    card.attach(&compat_key, 0, 3, 1, 1);
    card.attach(&compat_value, 1, 3, 1, 1);

    content.append(&card);
    root.append(&content);

    let footer = modal_footer();
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let close_btn = modal_button(tr!(Close), None);
    close_btn.set_receives_default(true);
    footer.append(&spacer);
    footer.append(&close_btn);
    root.append(&footer);

    dialog.set_child(Some(&root));
    dialog.set_default_widget(Some(&close_btn));

    let dlg = dialog.downgrade();
    close_btn.connect_clicked(move |_| {
        // Close the dialog if it is still alive.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });

    // Choice: hold weak references so the monitor stops updating once the dialog is closed.
    let dialog_ref = dialog.downgrade();
    let version_ref = github_version_label.downgrade();
    let refresh_ref = refresh_button.downgrade();
    let alert_box_ref = alert_box.downgrade();
    let alert_title_ref = alert_title.downgrade();
    let alert_detail_ref = alert_detail.downgrade();
    let alert_link_ref = alert_link.downgrade();
    monitor.subscribe(move |state| {
        // Unsubscribe if the dialog or any status widget has been dropped.
        let (
            Some(_dialog),
            Some(version_label),
            Some(refresh_button),
            Some(alert_box),
            Some(alert_title),
            Some(alert_detail),
            Some(alert_link),
        ) = (
            dialog_ref.upgrade(),
            version_ref.upgrade(),
            refresh_ref.upgrade(),
            alert_box_ref.upgrade(),
            alert_title_ref.upgrade(),
            alert_detail_ref.upgrade(),
            alert_link_ref.upgrade(),
        )
        else {
            return false;
        };
        match state {
            // Show checking status and disable refresh while a request is active.
            UpdateState::Checking => {
                version_label.set_label(tr!(CheckingUpdates));
                version_label.remove_css_class("about-version-new");
                version_label.remove_css_class("status-error");
                version_label.set_tooltip_text(None);
                refresh_button.set_sensitive(false);
                alert_box.set_visible(false);
            }
            // Re-enable refresh and display whether the latest release is newer or current.
            UpdateState::Checked(release) => {
                refresh_button.set_sensitive(true);
                version_label.remove_css_class("status-error");
                version_label.set_tooltip_text(None);
                // Emphasize the version and reveal the alert card when an update exists.
                if release.is_newer_than_current() {
                    version_label.set_label(&release.tag);
                    version_label.add_css_class("about-version-new");
                    alert_title.set_label(&tr!(UpdateAvailableTitle, version = release.tag));
                    alert_detail.set_label(&tr!(
                        UpdateAvailableDetail,
                        current = updates::current_tag(),
                        latest = release.tag
                    ));
                    alert_link.set_uri(&release.url);
                    alert_box.set_visible(true);
                } else {
                    // Show an up-to-date suffix and hide the alert card when already current.
                    version_label.set_label(&format!("{} · {}", release.tag, tr!(UpToDate)));
                    version_label.remove_css_class("about-version-new");
                    alert_box.set_visible(false);
                }
            }
            // Re-enable refresh and attach the error message as a tooltip on failure.
            UpdateState::Failed(error) => {
                refresh_button.set_sensitive(true);
                version_label.set_label(tr!(UpdateCheckFailed));
                version_label.remove_css_class("about-version-new");
                version_label.set_tooltip_text(Some(error.as_str()));
                alert_box.set_visible(false);
            }
        }
        true
    });

    dialog.present();
}
