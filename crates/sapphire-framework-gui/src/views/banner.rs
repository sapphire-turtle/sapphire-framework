use std::sync::atomic::{AtomicBool, Ordering};

use sapphire_backend::protocol::ReleaseInfo;

use crate::client::{Command, CommandError, CommandOutput, Conn, ServerState};

/// Whether this process hosts the app server itself, as a phone does and a desktop does
/// not. Set by [`mobile::start_services`](crate::mobile::start_services) before the window
/// is built, and read here so the banner offers no service to install where there is none.
static SERVER_HOSTED: AtomicBool = AtomicBool::new(false);

/// Say that this process hosts the app server, so [`ServiceStatusBanner`] offers no
/// service install. Called by the platform entries, once, before the window is built.
pub fn set_server_hosted() {
    SERVER_HOSTED.store(true, Ordering::SeqCst);
}

use super::{ViewCtx, backend_error, error_line, register};
use crate::i18n::Message;
use corundum_framework_gui::tr;

/// The status line: is the app server up. The shell shows it when something is wrong
/// ([`Health::Problem`](crate::Health::Problem)), and Settings shows it under About.
///
/// On a phone the server is in this process, so there is no service to install: a server
/// that is not answering is said to be down, and [`ServiceStatusBanner::hosted`] says so.
#[derive(Default)]
pub struct ServiceStatusBanner {
    error: Option<Message>,
    /// The command the last install failure says to run by hand.
    manual: Option<String>,
    /// This process hosts the app server, so there is no service to install (a phone).
    hosted: bool,
}

impl ServiceStatusBanner {
    /// Render. Returns a [`Command::ServiceInstall`] when the start button is clicked.
    pub fn ui(&mut self, ui: &mut egui::Ui, cx: &ViewCtx) -> Option<Command> {
        register(ui);
        let mut out = None;
        if !cx.snapshot.fetched {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr!(ui, "sapphire-banner-connecting"));
            });
            return None;
        }
        let ctx = ui.ctx().clone();
        let server = describe(&ctx, &cx.snapshot.server, |s| {
            format!("v{}", s.info.version.clone().unwrap_or_default())
        });
        ui.horizontal_wrapped(|ui| {
            ui.strong(cx.app_name);
            ui.label(&server);
            if !self.hosted
                && matches!(cx.snapshot.server, Conn::Absent)
                && ui
                    .add_enabled(
                        !cx.busy,
                        egui::Button::new(tr!(ui, "sapphire-banner-install")),
                    )
                    .clicked()
            {
                out = Some(Command::ServiceInstall);
            }
        });
        if let Some(release) = available_release(&cx.snapshot.server) {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr!(
                    ui,
                    "sapphire-banner-update",
                    app = cx.app_name,
                    version = release.version.as_str()
                ));
                ui.hyperlink_to(tr!(ui, "sapphire-banner-release-notes"), &release.url);
            });
        }
        if cx.busy {
            ui.spinner();
        }
        error_line(ui, &mut self.error);
        if self.error.is_some()
            && let Some(command) = self.manual.clone()
        {
            ui.horizontal(|ui| {
                ui.small(tr!(ui, "sapphire-banner-by-hand"));
                ui.monospace(&command);
                if ui.small_button(tr!(ui, "sapphire-action-copy")).clicked() {
                    ui.ctx().copy_text(command.clone());
                }
            });
        }
        out
    }

    /// Say this process hosts the app server, as a phone's does: the banner then reports
    /// the server as down rather than offering a service to install.
    pub fn hosted(&mut self) {
        self.hosted = true;
    }

    /// Show an install failure (it carries the command to run by hand).
    pub fn on_outcome(&mut self, result: &Result<CommandOutput, CommandError>) {
        self.error = result.as_ref().err().map(|e| backend_error(&e.message));
        self.manual = result
            .as_ref()
            .err()
            .and_then(|e| manual_command(&e.message))
            .map(str::to_owned);
    }
}

/// The newer release the app server found, if it found one.
fn available_release(server: &Conn<ServerState>) -> Option<&ReleaseInfo> {
    let Conn::Up(state) = server else { return None };
    let update = state.update.as_ref()?;
    if update.enabled && update.update_available {
        update.latest.as_ref()
    } else {
        None
    }
}

fn describe<T>(ctx: &egui::Context, conn: &Conn<T>, up: impl Fn(&T) -> String) -> String {
    match conn {
        Conn::Absent => tr!(ctx, "sapphire-banner-not-running"),
        Conn::Incompatible(msg) => tr!(ctx, "sapphire-banner-incompatible", message = msg.as_str()),
        Conn::Error(msg) => tr!(ctx, "sapphire-banner-error", message = msg.as_str()),
        Conn::Up(t) => tr!(ctx, "sapphire-banner-running", version = up(t)),
    }
}

/// The command an install failure says to run by hand: whatever follows its last `run: `.
fn manual_command(message: &str) -> Option<&str> {
    let (_, command) = message.rsplit_once("run: ")?;
    let command = command.trim();
    (!command.is_empty()).then_some(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Snapshot;

    #[test]
    fn the_manual_command_is_what_follows_run() {
        assert_eq!(
            manual_command(r"access denied; run: C:\x\sapphire-notes.exe service install"),
            Some(r"C:\x\sapphire-notes.exe service install")
        );
        assert_eq!(
            manual_command("/a/b was not found; run: /a/b service install\n"),
            Some("/a/b service install")
        );
        assert_eq!(manual_command("closed"), None);
        assert_eq!(manual_command("run: "), None);
    }

    fn server(update: Option<sapphire_backend::protocol::UpdateStatus>) -> Conn<ServerState> {
        Conn::Up(ServerState::for_tests(None, update))
    }

    #[test]
    fn only_a_found_newer_release_is_shown() {
        use sapphire_backend::protocol::UpdateStatus;
        let release = ReleaseInfo {
            version: "0.20.0".into(),
            url: "https://example.invalid/v0.20.0".into(),
        };
        let found = UpdateStatus {
            enabled: true,
            latest: Some(release.clone()),
            update_available: true,
            last_error: None,
        };
        assert_eq!(
            available_release(&server(Some(found.clone()))),
            Some(&release)
        );
        let current = UpdateStatus {
            update_available: false,
            ..found
        };
        assert_eq!(available_release(&server(Some(current))), None);
        // An older server, or one not checking, says nothing.
        assert_eq!(available_release(&server(None)), None);
        assert_eq!(available_release(&Conn::Absent), None);
    }

    #[test]
    fn an_install_failure_renders_with_its_copy_row() {
        let mut banner = ServiceStatusBanner::default();
        banner.on_outcome(&Err("exit status 1; run: /a/b service install".into()));
        let snapshot = crate::client::Snapshot {
            fetched: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let cx = ViewCtx {
                snapshot: &snapshot,
                app_name: "app",
                busy: false,
            };
            assert!(banner.ui(ui, &cx).is_none());
        });
        output.textures_delta.clear();
        assert!(banner.error.is_some());
    }

    /// A phone hosts its server in this process, so the banner offers no service to
    /// install and a server that is not answering reads as down.
    #[test]
    fn a_hosted_banner_offers_no_service_install() {
        let snapshot = Snapshot {
            fetched: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut hosted = ServiceStatusBanner::default();
        hosted.hosted();
        let mut desktop = ServiceStatusBanner::default();
        let mut hosted_texts = Vec::new();
        let mut desktop_texts = Vec::new();
        for (banner, texts) in [
            (&mut hosted, &mut hosted_texts),
            (&mut desktop, &mut desktop_texts),
        ] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let cx = ViewCtx {
                    snapshot: &snapshot,
                    app_name: "app",
                    busy: false,
                };
                assert!(banner.ui(ui, &cx).is_none());
            });
            output.textures_delta.clear();
            for clipped in &output.shapes {
                crate::test_support::collect_texts(&clipped.shape, texts);
            }
        }
        assert!(
            hosted.hosted,
            "the phone's banner knows it hosts the server"
        );
        assert!(!desktop.hosted);
        let install = tr!(&ctx, "sapphire-banner-install");
        assert!(
            !hosted_texts.iter().any(|t| t == install.as_str()),
            "a phone offers no service to install"
        );
        assert!(
            desktop_texts.iter().any(|t| t == install.as_str()),
            "a desktop still offers it"
        );
    }
}
