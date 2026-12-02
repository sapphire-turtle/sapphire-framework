use crate::theme::Swatch;

use super::model::embedding_status;
use super::{ViewCtx, register, unavailable};
use crate::i18n::Message;
use corundum_framework_gui::tr;

/// What the app server embeds with (`embed.info`): the model, whether it is loaded, and why
/// nothing runs when nothing does. Read-only; the Embedding section's settings page, shown
/// below it, edits the models (the workspace's) and the switches (this device's).
#[derive(Default)]
pub struct EmbeddingView {}

impl EmbeddingView {
    /// Render.
    pub fn ui(&mut self, ui: &mut egui::Ui, cx: &ViewCtx) {
        register(ui);
        ui.horizontal(|ui| {
            ui.heading(tr!(ui, "sapphire-embedding-title"));
            if cx.busy {
                ui.spinner();
            }
        });
        ui.separator();
        let Some(server) = cx.snapshot.server.up() else {
            unavailable(
                ui,
                Message::new("sapphire-unavailable-server").arg("app", cx.app_name),
            );
            return;
        };
        let Some(info) = &server.embed else {
            ui.label(tr!(ui, "sapphire-embedding-unknown"));
            return;
        };
        let (line, warn) = embedding_status(info);
        let line = line.text(ui.ctx());
        if warn {
            ui.colored_label(crate::theme::current(ui.ctx()).text(Swatch::WARNING), line);
        } else {
            ui.label(line);
        }
        ui.small(tr!(ui, "sapphire-embedding-scopes"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{Conn, ServerState, Snapshot};
    use crate::test_support::{english_ctx, render_in};
    use sapphire_backend::protocol::{EmbedInfoResult, EmbedModelInfo, EmbedNote};

    fn drawn(info: Option<EmbedInfoResult>) -> String {
        let mut state = ServerState::for_tests(None, None);
        state.embed = info;
        let snapshot = Snapshot {
            fetched: true,
            server: Conn::Up(state),
        };
        let mut view = EmbeddingView::default();
        render_in(&english_ctx(), [800.0, 600.0], |ui| {
            let cx = ViewCtx {
                snapshot: &snapshot,
                app_name: "app",
                busy: false,
            };
            view.ui(ui, &cx);
        })
        .join("\n")
    }

    #[test]
    fn the_page_says_what_the_server_embeds_with_and_why_not() {
        let on = drawn(Some(EmbedInfoResult {
            enabled: true,
            model: Some(EmbedModelInfo {
                model: "m".into(),
                dimension: 8,
                template_version: 0,
                revision: None,
                max_tokens: None,
                images: false,
            }),
            loaded: false,
            note: Some(EmbedNote::KeyMissing),
        }));
        assert!(on.contains("Embedding with m (8 dimensions)"), "{on}");
        assert!(on.contains("no API key"), "{on}");

        let off = drawn(Some(EmbedInfoResult {
            note: Some(EmbedNote::NotConfigured),
            ..EmbedInfoResult::default()
        }));
        assert!(
            off.contains("Embedding is off: no model is configured"),
            "{off}"
        );

        assert!(drawn(None).contains("does not say"), "an older server");
    }
}
