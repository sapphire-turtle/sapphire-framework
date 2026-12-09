use std::collections::HashMap;

use egui::{Align, Layout};

use crate::theme::{Swatch, Tone};
use grain_id::GrainId;

use crate::client::{Command, CommandError, CommandOutput};

use super::model::{
    TTL_CHOICES, prune_edits, prune_name_edits, record_edit, role_badges, short_id, valid_name,
};
use super::{
    ViewCtx, backend_error, error_line, register, type_to_confirm, unavailable, with_strong_name,
};
use crate::i18n::Message;
use corundum_framework_gui::tr;

/// Issue an invite: a name and a lifetime in, a ticket out.
#[derive(Default)]
pub struct InviteDialog {
    open: bool,
    name: String,
    ttl: usize,
    ticket: Option<String>,
    /// The name the last ticket was requested for: the joiner must type exactly this.
    invited: Option<String>,
    error: Option<Message>,
}

impl InviteDialog {
    /// Show the dialog, fresh.
    pub fn open(&mut self) {
        *self = InviteDialog {
            open: true,
            ttl: 1,
            ..InviteDialog::default()
        };
    }

    /// Render as a centred window while open. Returns [`Command::DeviceInvite`] on submit.
    pub fn ui(&mut self, ui: &mut egui::Ui, cx: &ViewCtx) -> Option<Command> {
        if !self.open {
            return None;
        }
        register(ui);
        let mut out = None;
        let mut open = true;
        egui::Window::new(tr!(ui, "sapphire-devices-invite-title"))
            .id(egui::Id::unique("device_invite"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                ui.set_min_width(380.0);
                if let Some(ticket) = &self.ticket {
                    ui.label(tr!(ui, "sapphire-devices-ticket"));
                    if let Some(name) = &self.invited {
                        let text = tr!(ui, "sapphire-devices-join-as", name = name.as_str());
                        with_strong_name(ui, &text, name);
                    }
                    // A phone scans it: typing a ticket on one is no way to join.
                    ui.vertical_centered(|ui| {
                        ui.add(corundum_framework_gui::qr::QrCode::new(ticket).side(240.0));
                    });
                    ui.add(
                        egui::TextEdit::multiline(&mut ticket.as_str())
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                    if ui.button(tr!(ui, "sapphire-action-copy")).clicked() {
                        ui.ctx().copy_text(ticket.clone());
                    }
                    return;
                }
                ui.label(tr!(ui, "sapphire-devices-new-name"));
                ui.text_edit_singleline(&mut self.name);
                ui.horizontal(|ui| {
                    ui.label(tr!(ui, "sapphire-devices-valid-for"));
                    for (i, (label, _)) in TTL_CHOICES.iter().enumerate() {
                        ui.selectable_value(&mut self.ttl, i, tr!(ui, label));
                    }
                });
                error_line(ui, &mut self.error);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let name = valid_name(&self.name);
                    if ui
                        .add_enabled(
                            !cx.busy && name.is_some(),
                            egui::Button::new(tr!(ui, "sapphire-devices-create-ticket")),
                        )
                        .clicked()
                        && let Some(name) = name
                    {
                        self.invited = Some(name.clone());
                        out = Some(Command::DeviceInvite {
                            name,
                            ttl_secs: Some(TTL_CHOICES[self.ttl].1),
                        });
                    }
                    if cx.busy {
                        ui.spinner();
                    }
                });
            });
        if !open {
            self.open = false;
        }
        out
    }

    /// Show the ticket, or the error. A ticket reopens the dialog if it was closed while
    /// the invite was running: it is shown only once, so it must not arrive unseen.
    pub fn on_outcome(&mut self, result: &Result<CommandOutput, CommandError>) {
        match result {
            Ok(CommandOutput::Ticket(t)) => {
                self.ticket = Some(t.clone());
                self.open = true;
            }
            Ok(_) => {}
            Err(e) => self.error = Some(backend_error(&e.message)),
        }
    }
}

/// The retire confirmation: the name to type, and the last failure.
#[derive(Default)]
struct RetireConfirm {
    name: String,
    typed: String,
    error: Option<Message>,
}

/// Which command the last send was, so its outcome goes back to the right place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Last {
    Invite,
    Retire,
}

/// The device screen: the workspace's devices (its ledger), invite, retire, restore, and
/// each one's election priority.
#[derive(Default)]
pub struct DeviceList {
    invite: InviteDialog,
    confirm: Option<RetireConfirm>,
    /// New names being edited, by device; sent on `DeviceRename`, dropped once the ledger
    /// holds the same name.
    name_edit: HashMap<GrainId, String>,
    /// Priorities being edited, by device; dropped once the ledger holds the same value.
    priority_edit: HashMap<GrainId, u8>,
    error: Option<Message>,
    last: Option<Last>,
}

impl DeviceList {
    /// Render.
    pub fn ui(&mut self, ui: &mut egui::Ui, cx: &ViewCtx) -> Option<Command> {
        register(ui);
        let mut out = None;
        let server = cx.snapshot.server.up();
        let synced = server
            .and_then(|s| s.current.as_ref())
            .is_some_and(|c| c.sync.enabled);
        ui.horizontal(|ui| {
            ui.heading(tr!(ui, "sapphire-devices-title"));
            if cx.busy {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        synced && !cx.busy,
                        egui::Button::new(tr!(ui, "sapphire-devices-invite")),
                    )
                    .clicked()
                {
                    self.invite.open();
                }
            });
        });
        ui.separator();
        error_line(ui, &mut self.error);
        let Some(server) = server else {
            unavailable(
                ui,
                Message::new("sapphire-unavailable-server").arg("app", cx.app_name),
            );
            return None;
        };
        let devices = match (&server.current, &server.devices) {
            (None, _) => {
                ui.label(tr!(ui, "sapphire-devices-no-workspace"));
                return None;
            }
            (Some(current), Some(devices)) if current.sync.enabled || devices.len() > 1 => devices,
            (Some(_), _) => {
                ui.label(tr!(ui, "sapphire-devices-not-synced"));
                return None;
            }
        };
        let (peers, roles) = server
            .peers
            .as_ref()
            .map_or((&[][..], &[][..]), |p| (&p.peers[..], &p.roles[..]));
        // Follow changes made elsewhere: only a value the user dialled in that differs from
        // the ledger's is kept, so an untouched row shows the ledger's priority, and an edit
        // the ledger now agrees with is no longer an edit.
        prune_edits(&mut self.priority_edit, devices);
        prune_name_edits(&mut self.name_edit, devices);
        for device in devices {
            let peer = peers.iter().find(|p| p.device_id == device.device_id);
            let retired = device.retired_at.is_some();
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let theme = crate::theme::current(ui.ctx());
                    let connected = device.this_device || peer.is_some_and(|p| p.connected);
                    let (dot, colour) = if connected && !retired {
                        ("●", theme.text(Swatch::SUCCESS))
                    } else {
                        ("○", theme.color(Tone::Muted, Swatch::Neutral))
                    };
                    ui.colored_label(colour, dot);
                    ui.strong(&device.name);
                    ui.small(short_id(&device.device_id));
                    for role in role_badges(device.device_id, roles) {
                        ui.small(format!("[{}]", crate::i18n::tr(ui.ctx(), role)));
                    }
                    if let Some(tier) = peer.and_then(|p| p.availability) {
                        ui.small(tr!(
                            ui,
                            "sapphire-devices-availability",
                            tier = u32::from(tier)
                        ))
                        .on_hover_text(tr!(ui, "sapphire-devices-availability-hover"));
                    }
                    if device.this_device {
                        ui.small(tr!(ui, "sapphire-devices-this"));
                    }
                    if retired {
                        ui.small(tr!(ui, "sapphire-devices-retired"));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if retired {
                            if ui
                                .add_enabled(
                                    !cx.busy,
                                    egui::Button::new(tr!(ui, "sapphire-action-restore")),
                                )
                                .clicked()
                            {
                                self.last = None;
                                out = Some(Command::DeviceRestore {
                                    selector: device.device_id.to_string(),
                                });
                            }
                            return;
                        }
                        if !device.this_device
                            && ui
                                .add_enabled(
                                    !cx.busy,
                                    egui::Button::new(tr!(ui, "sapphire-action-retire")),
                                )
                                .clicked()
                        {
                            self.confirm = Some(RetireConfirm {
                                name: device.name.clone(),
                                ..RetireConfirm::default()
                            });
                        }
                        let mut p = self
                            .priority_edit
                            .get(&device.device_id)
                            .copied()
                            .unwrap_or(device.priority);
                        if ui
                            .add_enabled(
                                !cx.busy && p != device.priority,
                                egui::Button::new(tr!(ui, "sapphire-action-set")),
                            )
                            .clicked()
                        {
                            self.last = None;
                            out = Some(Command::DevicePrioritySet {
                                selector: device.device_id.to_string(),
                                priority: p,
                            });
                        }
                        let prefix = format!("{} ", tr!(ui, "sapphire-devices-priority"));
                        ui.add_enabled(
                            !cx.busy,
                            egui::DragValue::new(&mut p).range(0..=255).prefix(prefix),
                        );
                        record_edit(&mut self.priority_edit, device, p);
                        // Rename: a text box holding the pending name (or the current one),
                        // sent as `DeviceRename` when it differs from the ledger's.
                        let mut pending = self
                            .name_edit
                            .get(&device.device_id)
                            .cloned()
                            .unwrap_or_else(|| device.name.clone());
                        if ui
                            .add_enabled(
                                !cx.busy
                                    && valid_name(&pending).is_some()
                                    && pending != device.name,
                                egui::Button::new(tr!(ui, "sapphire-action-rename")),
                            )
                            .clicked()
                            && let Some(name) = valid_name(&pending)
                        {
                            self.last = None;
                            out = Some(Command::DeviceRename {
                                selector: device.device_id.to_string(),
                                name,
                            });
                        }
                        ui.add_enabled(
                            !cx.busy,
                            egui::TextEdit::singleline(&mut pending).desired_width(120.0),
                        );
                        if pending == device.name {
                            self.name_edit.remove(&device.device_id);
                        } else {
                            self.name_edit.insert(device.device_id, pending);
                        }
                    });
                });
            });
        }

        if let Some(c) = self.invite.ui(ui, cx) {
            self.last = Some(Last::Invite);
            out = Some(c);
        }
        if let Some(c) = self.confirm_ui(ui, cx) {
            self.last = Some(Last::Retire);
            out = Some(c);
        }
        out
    }

    fn confirm_ui(&mut self, ui: &mut egui::Ui, cx: &ViewCtx) -> Option<Command> {
        let confirm = self.confirm.as_mut()?;
        let mut out = None;
        let mut open = true;
        let mut cancel = false;
        egui::Window::new(tr!(ui, "sapphire-devices-retire-title"))
            .id(egui::Id::unique("device_retire"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                ui.label(tr!(ui, "sapphire-devices-retire-body"));
                type_to_confirm(ui, &confirm.name);
                ui.text_edit_singleline(&mut confirm.typed);
                error_line(ui, &mut confirm.error);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let matches = confirm.typed.trim() == confirm.name;
                    if ui
                        .add_enabled(
                            matches && !cx.busy,
                            egui::Button::new(tr!(ui, "sapphire-action-retire")),
                        )
                        .clicked()
                    {
                        confirm.error = None;
                        out = Some(Command::DeviceRetire {
                            selector: confirm.name.clone(),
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

    /// Route the result: to the invite dialog or the retire confirmation, whichever sent it.
    pub fn on_outcome(&mut self, result: &Result<CommandOutput, CommandError>) {
        match self.last.take() {
            // A failed invite whose dialog was closed meanwhile shows on the screen's line.
            Some(Last::Invite) => match result {
                Err(e) if !self.invite.open => self.error = Some(backend_error(&e.message)),
                _ => self.invite.on_outcome(result),
            },
            Some(Last::Retire) => match (result, self.confirm.as_mut()) {
                (Ok(_), _) => self.confirm = None,
                (Err(e), Some(c)) => c.error = Some(backend_error(&e.message)),
                (Err(e), None) => self.error = Some(backend_error(&e.message)),
            },
            None => {
                if let Err(e) = result {
                    self.error = Some(backend_error(&e.message));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_ticket_is_routed_even_after_a_retire_was_opened() {
        let mut list = DeviceList::default();
        list.invite.open();
        list.last = Some(Last::Invite);
        list.on_outcome(&Ok(CommandOutput::Ticket("t".into())));
        assert_eq!(list.invite.ticket.as_deref(), Some("t"));
        assert!(list.last.is_none());
    }

    #[test]
    fn a_ticket_that_arrives_after_the_dialog_closed_reopens_it() {
        let mut list = DeviceList::default();
        list.invite.open();
        list.invite.invited = Some("laptop".into());
        list.last = Some(Last::Invite);
        // The user closes the dialog while the invite is still running.
        list.invite.open = false;
        list.on_outcome(&Ok(CommandOutput::Ticket("t".into())));
        assert!(list.invite.open, "the ticket must be shown");
        assert_eq!(list.invite.ticket.as_deref(), Some("t"));
        assert_eq!(list.invite.invited.as_deref(), Some("laptop"));
    }

    #[test]
    fn an_invite_failure_after_the_dialog_closed_goes_to_the_error_line() {
        let mut list = DeviceList::default();
        list.invite.open();
        list.last = Some(Last::Invite);
        list.invite.open = false;
        list.on_outcome(&Err("boom".into()));
        assert_eq!(list.error, Some(backend_error("boom")));
    }

    #[test]
    fn retire_failure_stays_in_the_open_confirm() {
        let mut list = DeviceList {
            confirm: Some(RetireConfirm {
                name: "laptop".into(),
                typed: "laptop".into(),
                error: None,
            }),
            last: Some(Last::Retire),
            ..DeviceList::default()
        };
        list.on_outcome(&Err("boom".into()));
        let c = list.confirm.as_ref().expect("confirm stays open");
        assert_eq!(c.error, Some(backend_error("boom")));
        assert!(list.error.is_none());
    }

    #[test]
    fn retire_success_closes_the_confirm() {
        let mut list = DeviceList {
            confirm: Some(RetireConfirm::default()),
            last: Some(Last::Retire),
            ..DeviceList::default()
        };
        list.on_outcome(&Ok(CommandOutput::Done));
        assert!(list.confirm.is_none());
    }

    #[test]
    fn open_resets_a_previous_ticket_and_error() {
        let mut d = InviteDialog::default();
        d.open();
        d.on_outcome(&Ok(CommandOutput::Ticket("old".into())));
        d.on_outcome(&Err("bad".into()));
        d.invited = Some("laptop".into());
        d.open();
        assert!(d.open && d.ticket.is_none() && d.error.is_none() && d.invited.is_none());
    }
}
