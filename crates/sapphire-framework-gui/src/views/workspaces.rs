use egui::{Align, Layout};

use crate::theme::{Swatch, Tone};

use crate::client::{Command, CommandError, CommandOutput};

use super::model::{
    Badge, badge, display_name, display_path, move_target, new_target_ok, valid_name,
};
use super::{ViewCtx, backend_error, error_line, register, type_to_confirm, unavailable};
use crate::i18n::Message;
use crate::platform;
use corundum_framework_gui::tr;

/// The remove confirmation: whether to delete the folder too, the name to type when it
/// does, and the last failure.
#[derive(Default)]
struct RemoveConfirm {
    name: String,
    delete: bool,
    typed: String,
    error: Option<Message>,
    /// A remove was sent from this dialog and has not come back yet.
    sent: bool,
}

/// Join a workspace with a ticket from one of its devices (`device invite` there): the
/// ticket, the name this device was invited as, whether it takes over that name's old
/// record, and — without a folder dialog — the name of its folder in the app's storage.
///
/// The name starts empty on purpose: the inviting device fixed it when it issued the ticket,
/// and the server refuses any other. The invite dialog shows the inviter which name to pass
/// on.
#[derive(Default)]
pub struct JoinDialog {
    ticket: String,
    device_name: String,
    /// Take over the existing record of that name, keeping its device id: a device that was
    /// a member before, re-pairing.
    claim: bool,
    /// The folder's name in the app's storage, where there is no folder dialog.
    folder: String,
    /// Whether `folder` came from the ticket rather than from the person, and so may be
    /// replaced while the ticket keeps changing.
    folder_from_ticket: bool,
    /// A QR scan under way, as [`platform::scan_qr`] returns it.
    #[cfg(feature = "qr-scan")]
    scan: Option<platform::Pending<Option<String>>>,
    error: Option<Message>,
}

impl JoinDialog {
    /// Reset the form.
    pub fn open(&mut self) {
        *self = JoinDialog::default();
    }

    /// The join to send for a workspace placed at `dir`, once the ticket and the name are
    /// filled in.
    fn submission(&self, dir: std::path::PathBuf) -> Option<Command> {
        Some(Command::WorkspaceJoin {
            ticket: valid_name(&self.ticket)?,
            dir,
            device_name: Some(valid_name(&self.device_name)?),
            claim: self.claim,
        })
    }

    /// Render the form inline. Returns [`Command::WorkspaceJoin`] on submit.
    pub fn ui(&mut self, ui: &mut egui::Ui, cx: &ViewCtx) -> Option<Command> {
        register(ui);
        let mut out = None;
        ui.horizontal(|ui| {
            ui.label(tr!(ui, "sapphire-join-ticket"));
            // Where egui has no clipboard of its own (Android), a ticket is pasted from here.
            if platform::needs_paste_button()
                && ui.small_button(tr!(ui, "sapphire-join-paste")).clicked()
                && let Some(text) = platform::clipboard_text()
            {
                self.set_ticket(text);
            }
        });
        // The inviting device shows the ticket as a QR code; the phone reads it here.
        #[cfg(feature = "qr-scan")]
        if platform::qr_scanner_available()
            && ui.small_button(tr!(ui, "sapphire-join-scan")).clicked()
        {
            self.scan = Some(platform::scan_qr(ui.ctx()));
        }
        #[cfg(feature = "qr-scan")]
        if let Some(read) = self.scan.as_mut().and_then(platform::Pending::poll) {
            self.scan = None;
            match read {
                Some(text) => self.set_ticket(text),
                // Closed or failed: the ticket is left as it was, and the platform has
                // already logged why.
                None => tracing::debug!("the invite's QR scan came back empty"),
            }
        }
        ui.add(
            egui::TextEdit::multiline(&mut self.ticket)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.label(tr!(ui, "sapphire-join-invited-name"));
        ui.text_edit_singleline(&mut self.device_name);
        ui.checkbox(&mut self.claim, tr!(ui, "sapphire-join-claim"));
        let storage = platform::app_storage().filter(|_| !platform::folder_picker_available());
        if storage.is_some() {
            ui.label(tr!(ui, "sapphire-join-folder"));
            ui.text_edit_singleline(&mut self.folder);
        }
        let ready = valid_name(&self.ticket).is_some()
            && valid_name(&self.device_name).is_some()
            && (storage.is_none() || platform::valid_workspace_name(self.folder.trim()));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !cx.busy && ready,
                    egui::Button::new(tr!(ui, "sapphire-join-button")),
                )
                .clicked()
            {
                let dir = match storage {
                    Some(storage) => {
                        let name = self.folder.trim();
                        let dir = storage.join(name);
                        if dir.exists() {
                            self.error =
                                Some(Message::new("sapphire-workspaces-exists").arg("name", name));
                            None
                        } else {
                            Some(dir)
                        }
                    }
                    None => platform::pick_folder(&tr!(ui, "sapphire-join-folder-title")).and_then(
                        |dir| match new_target_ok(&dir, cx.app_name) {
                            Ok(()) => Some(dir),
                            Err(e) => {
                                self.error = Some(e);
                                None
                            }
                        },
                    ),
                };
                out = dir.and_then(|dir| self.submission(dir));
            }
            if cx.busy {
                ui.spinner();
            }
        });
        error_line(ui, &mut self.error);
        out
    }

    /// Take `text` as the ticket, and with it the folder's name the ticket suggests —
    /// unless the person has typed a folder of their own, which is then left alone.
    fn set_ticket(&mut self, text: String) {
        self.ticket = text;
        if !self.folder_from_ticket && !self.folder.trim().is_empty() {
            return;
        }
        match folder_name_from_ticket(&self.ticket) {
            Some(name) => {
                self.folder = name;
                self.folder_from_ticket = true;
            }
            None => self.folder_from_ticket = false,
        }
    }

    /// Clear on success, show the error otherwise.
    pub fn on_outcome(&mut self, result: &Result<CommandOutput, CommandError>) {
        match result {
            Ok(_) => *self = JoinDialog::default(),
            Err(e) => self.error = Some(backend_error(&e.message)),
        }
    }
}

/// The folder name a ticket suggests: the name it carries, or its last `/`-separated
/// segment. Plain string logic, so a join can be tested without a ticket's format.
///
/// The ticket is opaque to this crate — the server is what reads it — so this takes the
/// last segment before any `?` or `#`, which is the workspace's name in the shapes invites
/// are written in today. A ticket that carries no name gives `None`, and the person types
/// the folder.
pub fn folder_name_from_ticket(ticket: &str) -> Option<String> {
    let ticket = ticket.trim();
    let ticket = ticket.split(['?', '#']).next().unwrap_or(ticket);
    let last = ticket.rsplit('/').next().unwrap_or(ticket);
    let name = last.trim_matches(':');
    (!name.is_empty()).then(|| name.to_owned())
}

/// The workspace screen: the one workspace the server serves (#215), the ways to switch
/// it — open another folder, create one, or join one another device syncs — and to move or
/// remove it.
#[derive(Default)]
pub struct WorkspacePicker {
    confirm: Option<RemoveConfirm>,
    error: Option<Message>,
    /// The name typed for a new workspace, where there is no folder dialog.
    new_name: String,
    join: JoinDialog,
    /// A join was sent from the form and has not come back yet.
    joining: bool,
}

impl WorkspacePicker {
    /// Render.
    pub fn ui(&mut self, ui: &mut egui::Ui, cx: &ViewCtx) -> Option<Command> {
        register(ui);
        let mut out = None;
        ui.horizontal(|ui| {
            ui.heading(tr!(ui, "sapphire-workspaces-title"));
            if cx.busy {
                ui.spinner();
            }
        });
        ui.separator();
        error_line(ui, &mut self.error);
        let Some(server) = cx.snapshot.server.up() else {
            unavailable(
                ui,
                Message::new("sapphire-unavailable-server").arg("app", cx.app_name),
            );
            return out;
        };

        match &server.current {
            None => {
                ui.label(tr!(ui, "sapphire-workspaces-none"));
                if let Some(c) = create_default_ui(ui, cx) {
                    out = Some(c);
                }
            }
            Some(current) => {
                let b = badge(current);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.strong(display_name(current));
                                let theme = crate::theme::current(ui.ctx());
                                let colour = match b {
                                    Badge::Syncing { .. } => theme.text(Swatch::SUCCESS),
                                    Badge::NotSynced => theme.color(Tone::Muted, Swatch::Neutral),
                                    _ => theme.text(Swatch::WARNING),
                                };
                                ui.colored_label(colour, b.label().text(ui.ctx()));
                            });
                            ui.small(display_path(&current.root).display().to_string());
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !cx.busy,
                                    egui::Button::new(tr!(ui, "sapphire-workspaces-remove")),
                                )
                                .clicked()
                            {
                                self.confirm = Some(RemoveConfirm {
                                    name: display_name(current),
                                    ..RemoveConfirm::default()
                                });
                            }
                            if platform::folder_picker_available()
                                && ui
                                    .add_enabled(
                                        current.reachable && !cx.busy,
                                        egui::Button::new(tr!(ui, "sapphire-workspaces-move")),
                                    )
                                    .clicked()
                                && let Some(dir) = platform::pick_folder(&tr!(
                                    ui,
                                    "sapphire-workspaces-move-title",
                                    name = display_name(current)
                                ))
                            {
                                match move_target(&dir, &current.root) {
                                    Ok(dir) => out = Some(Command::WorkspaceMove { dir }),
                                    Err(e) => self.error = Some(e),
                                }
                            }
                            if platform::file_manager_available()
                                && ui
                                    .add_enabled(
                                        current.reachable,
                                        egui::Button::new(tr!(
                                            ui,
                                            "sapphire-workspaces-show-folder"
                                        )),
                                    )
                                    .clicked()
                            {
                                platform::open_in_file_manager(&display_path(&current.root));
                            }
                            let (label, cmd) = if current.sync.enabled {
                                (
                                    tr!(ui, "sapphire-workspaces-stop-sync"),
                                    Command::SyncDisable,
                                )
                            } else {
                                (
                                    tr!(ui, "sapphire-workspaces-start-sync"),
                                    Command::SyncEnable,
                                )
                            };
                            if ui
                                .add_enabled(
                                    current.reachable && !cx.busy,
                                    egui::Button::new(label),
                                )
                                .clicked()
                            {
                                out = Some(cmd);
                            }
                        });
                    });
                });
            }
        }

        ui.add_space(12.0);
        ui.strong(tr!(ui, "sapphire-workspaces-switch"));
        ui.small(tr!(ui, "sapphire-workspaces-switch-hint"));
        if let Some(storage) =
            platform::app_storage().filter(|_| !platform::folder_picker_available())
        {
            if let Some(c) = self.new_in_storage_ui(ui, cx, storage) {
                out = Some(c);
            }
        } else {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !cx.busy,
                        egui::Button::new(tr!(ui, "sapphire-workspaces-open-folder")),
                    )
                    .clicked()
                    && let Some(dir) =
                        platform::pick_folder(&tr!(ui, "sapphire-workspaces-open-title"))
                {
                    out = Some(if dir.join(format!(".{}", cx.app_name)).is_dir() {
                        Command::WorkspaceSelect { dir }
                    } else {
                        // A folder that is not a workspace yet becomes one.
                        Command::WorkspaceInit { dir, sync: false }
                    });
                }
                if ui
                    .add_enabled(
                        !cx.busy,
                        egui::Button::new(tr!(ui, "sapphire-workspaces-new")),
                    )
                    .clicked()
                    && let Some(dir) =
                        platform::pick_folder(&tr!(ui, "sapphire-workspaces-new-title"))
                {
                    match new_target_ok(&dir, cx.app_name) {
                        Ok(()) => out = Some(Command::WorkspaceInit { dir, sync: true }),
                        Err(e) => self.error = Some(e),
                    }
                }
            });
        }

        ui.add_space(12.0);
        ui.strong(tr!(ui, "sapphire-workspaces-join"));
        let hint = if platform::qr_scanner_available() {
            tr!(ui, "sapphire-workspaces-join-hint-scan")
        } else {
            tr!(ui, "sapphire-workspaces-join-hint")
        };
        ui.small(hint);
        if let Some(c) = self.join.ui(ui, cx) {
            self.joining = true;
            out = Some(c);
        }
        if let Some(c) = self.confirm_ui(ui, cx) {
            out = Some(c);
        }
        out
    }

    /// "New workspace" without a folder dialog: a name, and a folder of that name in the
    /// app's storage.
    fn new_in_storage_ui(
        &mut self,
        ui: &mut egui::Ui,
        cx: &ViewCtx,
        storage: &std::path::Path,
    ) -> Option<Command> {
        let mut out = None;
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_name)
                    .hint_text(tr!(ui, "sapphire-workspaces-new-name"))
                    .desired_width(180.0),
            );
            let name = self.new_name.trim();
            let valid = platform::valid_workspace_name(name);
            if ui
                .add_enabled(
                    valid && !cx.busy,
                    egui::Button::new(tr!(ui, "sapphire-action-create")),
                )
                .clicked()
            {
                let dir = storage.join(name);
                if dir.exists() && !dir.join(format!(".{}", cx.app_name)).is_dir() {
                    self.error = Some(Message::new("sapphire-workspaces-exists").arg("name", name));
                } else {
                    out = Some(if dir.exists() {
                        Command::WorkspaceSelect { dir }
                    } else {
                        Command::WorkspaceInit { dir, sync: true }
                    });
                    self.new_name.clear();
                }
            }
        });
        out
    }

    fn confirm_ui(&mut self, ui: &mut egui::Ui, cx: &ViewCtx) -> Option<Command> {
        let confirm = self.confirm.as_mut()?;
        let mut out = None;
        let mut open = true;
        let mut cancel = false;
        egui::Window::new(tr!(ui, "sapphire-workspaces-remove-title"))
            .id(egui::Id::unique("workspace_remove"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                ui.label(tr!(
                    ui,
                    "sapphire-workspaces-remove-body",
                    name = confirm.name.as_str()
                ));
                ui.checkbox(
                    &mut confirm.delete,
                    tr!(ui, "sapphire-workspaces-delete-too"),
                );
                if confirm.delete {
                    type_to_confirm(ui, &confirm.name);
                    ui.text_edit_singleline(&mut confirm.typed);
                }
                error_line(ui, &mut confirm.error);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ready = !confirm.delete || confirm.typed.trim() == confirm.name;
                    let label = if confirm.delete {
                        tr!(ui, "sapphire-workspaces-remove-delete")
                    } else {
                        tr!(ui, "sapphire-action-remove")
                    };
                    if ui
                        .add_enabled(ready && !cx.busy, egui::Button::new(label))
                        .clicked()
                    {
                        confirm.error = None;
                        confirm.sent = true;
                        out = Some(Command::WorkspaceRemove {
                            delete: confirm.delete,
                        });
                    }
                    if ui.button(tr!(ui, "sapphire-action-cancel")).clicked() {
                        cancel = true;
                    }
                    if cx.busy {
                        ui.spinner();
                    }
                });
            });
        if cancel || !open {
            self.confirm = None;
        }
        out
    }

    /// Route the result: a join's back to its form, a remove's back to its dialog, which
    /// closes on success; any other failure to the error line.
    pub fn on_outcome(&mut self, result: &Result<CommandOutput, CommandError>) {
        if std::mem::take(&mut self.joining) {
            self.join.on_outcome(result);
            return;
        }
        match (result, self.confirm.as_mut()) {
            (Ok(_), Some(c)) if c.sent => self.confirm = None,
            (Err(e), Some(c)) if c.sent => {
                c.sent = false;
                c.error = Some(backend_error(&e.message));
            }
            (Err(e), _) => self.error = Some(backend_error(&e.message)),
            (Ok(_), _) => {}
        }
    }
}

/// With no workspace yet, the one step that needs no folder: create the app's default
/// workspace, `<data dir>/workspaces/default`, and sync it — or select it, when a removed
/// one is still there.
fn create_default_ui(ui: &mut egui::Ui, cx: &ViewCtx) -> Option<Command> {
    let dir = sapphire_workspace::default_workspace_dir(cx.app_name);
    let mut out = None;
    ui.add_space(6.0);
    if ui
        .add_enabled(
            !cx.busy,
            egui::Button::new(tr!(ui, "sapphire-workspaces-create-default")),
        )
        .clicked()
    {
        out = Some(default_workspace_command(dir.clone(), cx.app_name));
    }
    ui.small(tr!(
        ui,
        "sapphire-workspaces-create-default-hint",
        path = display_path(&dir).display().to_string()
    ));
    out
}

/// What "create a workspace" sends for the default workspace at `dir`: an init, which makes
/// the folder, or a select when a workspace is there already (one removed without deleting
/// its folder).
fn default_workspace_command(dir: std::path::PathBuf, app_name: &str) -> Command {
    if dir.join(format!(".{app_name}")).is_dir() {
        Command::WorkspaceSelect { dir }
    } else {
        Command::WorkspaceInit { dir, sync: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remove_outcome_closes_its_dialog_or_shows_there() {
        let mut picker = WorkspacePicker {
            confirm: Some(RemoveConfirm {
                name: "notes".into(),
                sent: true,
                ..RemoveConfirm::default()
            }),
            ..WorkspacePicker::default()
        };
        picker.on_outcome(&Err("busy".into()));
        let c = picker.confirm.as_ref().expect("stays open on failure");
        assert_eq!(c.error, Some(backend_error("busy")));
        assert!(picker.error.is_none());

        picker.confirm.as_mut().unwrap().sent = true;
        picker.on_outcome(&Ok(CommandOutput::Done));
        assert!(picker.confirm.is_none(), "closes on success");
    }

    #[test]
    fn the_default_workspace_is_created_or_selected_when_already_there() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("workspaces").join("default");
        assert!(matches!(
            default_workspace_command(dir.clone(), "sapphire-gui-test"),
            Command::WorkspaceInit { sync: true, .. }
        ));
        std::fs::create_dir_all(dir.join(".sapphire-gui-test")).unwrap();
        assert!(matches!(
            default_workspace_command(dir, "sapphire-gui-test"),
            Command::WorkspaceSelect { .. }
        ));
    }

    #[test]
    fn other_failures_go_to_the_error_line_even_with_the_dialog_open() {
        let mut picker = WorkspacePicker {
            confirm: Some(RemoveConfirm::default()),
            ..WorkspacePicker::default()
        };
        picker.on_outcome(&Err("move failed".into()));
        assert_eq!(picker.error, Some(backend_error("move failed")));
        assert!(picker.confirm.as_ref().unwrap().error.is_none());
    }

    #[test]
    fn a_join_outcome_goes_back_to_its_form() {
        let mut picker = WorkspacePicker {
            joining: true,
            ..WorkspacePicker::default()
        };
        picker.join.ticket = "t".into();
        picker.on_outcome(&Err("already used".into()));
        assert_eq!(picker.join.error, Some(backend_error("already used")));
        assert!(picker.error.is_none());
        assert_eq!(picker.join.ticket, "t", "kept to try again");

        picker.joining = true;
        picker.on_outcome(&Ok(CommandOutput::Done));
        assert!(picker.join.ticket.is_empty(), "cleared on success");
    }

    /// The folder's name comes from the ticket's own workspace, so the person types only
    /// the name the invite fixed; a name typed by hand is left alone while the ticket
    /// changes, and a new ticket after a cleared form fills it again.
    #[test]
    fn the_folder_name_follows_the_ticket_until_it_is_typed() {
        let mut join = JoinDialog::default();
        join.set_ticket(" sapphire:abc ".into());
        assert_eq!(
            join.folder, "sapphire:abc",
            "an opaque ticket gives no name"
        );
        // The person renames it: a later ticket no longer overwrites it.
        join.folder = "notes".into();
        join.folder_from_ticket = false;
        join.set_ticket("sapphire:xyz".into());
        assert_eq!(join.folder, "notes");
        // A cleared form takes the new ticket's name.
        join.open();
        join.set_ticket("sapphire:xyz".into());
        assert_eq!(join.folder, "sapphire:xyz");
    }

    #[test]
    fn a_join_needs_the_ticket_and_the_invited_name() {
        let mut join = JoinDialog {
            ticket: " sapphire:abc ".into(),
            ..JoinDialog::default()
        };
        assert!(join.submission("/w".into()).is_none());
        join.device_name = "phone".into();
        join.claim = true;
        assert!(matches!(
            join.submission("/w".into()),
            Some(Command::WorkspaceJoin { ticket, device_name: Some(name), claim: true, .. })
                if ticket == "sapphire:abc" && name == "phone"
        ));
    }
}
