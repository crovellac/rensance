use super::{Rensance, commands::Dialog};
use crate::{
    project,
    session::{self, Preferences, Recovery, Theme},
};
use eframe::egui::{self, Context, Ui};

impl Rensance {
    pub fn desktop(ctx: &Context) -> Self {
        let mut app = Self::new(ctx);
        match session::directory() {
            Ok(dir) => {
                match Preferences::load(&dir) {
                    Ok(prefs) => app.apply_preferences(ctx, prefs),
                    Err(err) => app.warning = Some(format!("Using default preferences. {err}")),
                }
                app.data_dir = Some(dir);
                app.start_recovery(true);
            }
            Err(err) => app.warning = Some(format!("Preferences and recovery unavailable. {err}")),
        }
        app
    }

    fn start_recovery(&mut self, existing: bool) {
        let Some(dir) = &self.data_dir else {
            return;
        };
        match Recovery::acquire(dir, existing) {
            Ok(slot) => {
                if slot.path.exists() {
                    self.dialog = Some(Dialog::Recover);
                }
                self.recovery = Some(slot);
            }
            Err(e) => self.warning = Some(format!("Recovery unavailable. {e}")),
        }
    }

    pub(super) fn recover(&mut self, limit: usize) {
        let Some(slot) = &self.recovery else {
            return;
        };
        match project::open(&slot.path, limit) {
            Ok(mut doc) => {
                doc.history.mark_recovered();
                self.painting = super::Painting::new(doc);
            }
            Err(e) => {
                let message = format!(
                    "Could not restore {}. The file has been kept.\n{e}",
                    slot.path.display()
                );
                self.defer_recovery();
                self.dialog = Some(Dialog::Error(message));
            }
        }
    }
    pub(super) fn defer_recovery(&mut self) {
        self.recovery = None;
        self.start_recovery(false);
    }
    pub(super) fn clear_recovery(&mut self) {
        if let Some(slot) = &mut self.recovery
            && let Err(err) = slot.clear()
        {
            self.warning = Some(format!("Could not remove the recovery file. {err}"));
        }
    }

    pub(super) fn maintain_recovery(&mut self, ctx: &Context) {
        if !self.closing
            && !matches!(self.dialog, Some(Dialog::Recover))
            && !self.painting.is_drawing()
            && !ctx.input(|i| i.pointer.any_down())
            && let Some(slot) = &mut self.recovery
            && let Err(err) = slot.tick(&self.painting.document, self.preferences.interval, ctx)
        {
            self.warning = Some(format!("Could not save recovery copy. {err}"));
        }
        if let Some(message) = &self.warning
            && self.dialog.is_none()
        {
            let mut open = true;
            egui::Window::new("Rensance notice")
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(message);
                });
            if !open {
                self.warning = None;
            }
        }
    }

    pub(super) fn apply_preferences(&mut self, ctx: &Context, prefs: Preferences) {
        ctx.set_theme(match prefs.theme {
            Theme::System => egui::ThemePreference::System,
            Theme::Light => egui::ThemePreference::Light,
            Theme::Dark => egui::ThemePreference::Dark,
        });
        self.preferences = prefs;
    }
    pub(super) fn save_preferences(&mut self, ctx: &Context, prefs: Preferences) {
        if let Some(dir) = &self.data_dir {
            if let Err(e) = prefs.save(dir) {
                self.dialog = Some(Dialog::Error(format!("Could not save preferences. {e}")));
                return;
            }
        } else {
            self.warning = Some("Preferences will only apply to this session.".into());
        }
        if prefs.interval == 0 {
            self.clear_recovery();
        }
        self.apply_preferences(ctx, prefs);
    }
}

pub(super) fn preferences(ui: &mut Ui, p: &mut Preferences) {
    ui.heading("Preferences");
    ui.label("Appearance");
    ui.horizontal(|ui| {
        for (theme, label) in [
            (Theme::System, "System"),
            (Theme::Light, "Light"),
            (Theme::Dark, "Dark"),
        ] {
            ui.selectable_value(&mut p.theme, theme, label);
        }
    });
    ui.label("Default resize method");
    sampling(ui, &mut p.smooth);
    ui.label("Save recovery copies of unsaved edits");
    ui.horizontal(|ui| {
        for (secs, label) in [
            (0, "Off"),
            (15, "15 seconds"),
            (60, "1 minute"),
            (300, "5 minutes"),
        ] {
            ui.selectable_value(&mut p.interval, secs, label);
        }
    });
    ui.small("Turning recovery off removes the current recovery copy.");
}

pub(super) fn sampling(ui: &mut Ui, smooth: &mut bool) {
    ui.horizontal(|ui| {
        ui.selectable_value(smooth, false, "Nearest • pixel art");
        ui.selectable_value(smooth, true, "Smooth • photos");
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::Document, files};
    #[test]
    fn recovery_keeps_original_separate_and_prompts_before_closing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery-0.rens");
        files::save(&path, &Document::blank(5, 7)).unwrap();
        let ctx = Context::default();
        let mut app = Rensance::new(&ctx);
        app.data_dir = Some(dir.path().into());
        app.start_recovery(true);
        assert!(matches!(app.dialog.take(), Some(Dialog::Recover)));
        app.defer_recovery();
        assert!(path.exists());
        drop(app);
        let mut app = Rensance::new(&ctx);
        app.data_dir = Some(dir.path().into());
        app.start_recovery(true);
        app.dialog = None;
        app.recover(8192);
        assert!(app.path.is_none());
        assert!(app.painting.document.history.modified());
        assert_eq!(app.painting.document.width, 5);
        assert!(path.exists());
        app.clear_recovery();
        assert!(!path.exists());
    }
}
