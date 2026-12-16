//! [`save_indicator`]: whether the save an app just made has reached a peer, drawn beside
//! that app's Save button (#433).
//!
//! The shell's status bar already says whether this device's edits have left
//! ([`Delivery`](crate::Delivery)); this is the same answer tied to one save, for the
//! screens whose side pane closes on save and so cannot show a status-bar line.

use crate::SaveDelivery;

/// Draw the indicator for `delivery` beside the app's Save button: an icon and a few
/// words, the detail on hover. Nothing is drawn when `delivery` is `None` — the workspace
/// is not synced, or the app server is not up.
///
/// An app calls this right after its Save button, and calls
/// [`Settings::note_saved`](crate::Settings::note_saved) once the save's call has
/// returned, so the ✓ it shows is one that came after that save.
pub fn save_indicator(ui: &mut egui::Ui, delivery: Option<&SaveDelivery>) {
    let Some(delivery) = delivery else {
        return;
    };
    let color = color(ui, delivery);
    let icon = match delivery {
        SaveDelivery::Syncing => crate::icons::refresh_cw(),
        SaveDelivery::Stuck => crate::icons::cloud_off(),
        SaveDelivery::Synced(_) => crate::icons::circle_check(),
    };
    let text = text(ui, delivery);
    let hover = match delivery {
        SaveDelivery::Synced(None) => {
            corundum_framework_gui::tr!(ui, "sapphire-save-synced-tooltip")
        }
        SaveDelivery::Synced(Some(_)) => {
            corundum_framework_gui::tr!(ui, "sapphire-save-delivered-tooltip")
        }
        SaveDelivery::Syncing => corundum_framework_gui::tr!(ui, "sapphire-save-syncing-tooltip"),
        SaveDelivery::Stuck => corundum_framework_gui::tr!(ui, "sapphire-save-stuck-tooltip"),
    };
    let label = ui.label(egui::RichText::new(text).color(color).small());
    let image = ui.add(
        egui::Image::new(icon)
            .fit_to_exact_size(egui::vec2(14.0, 14.0))
            .tint(color),
    );
    label.union(image).on_hover_text(hover);
}

/// What the indicator says, in a few words.
fn text(ui: &egui::Ui, delivery: &SaveDelivery) -> String {
    use corundum_framework_gui::tr;
    match delivery {
        SaveDelivery::Syncing => tr!(ui, "sapphire-save-syncing"),
        SaveDelivery::Stuck => tr!(ui, "sapphire-save-stuck"),
        SaveDelivery::Synced(None) => tr!(ui, "sapphire-save-synced"),
        SaveDelivery::Synced(Some(delivered)) => {
            let time = delivered
                .at
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%H:%M")
                .to_string();
            tr!(
                ui,
                "sapphire-save-synced-to",
                peer = delivered.device_name.as_str(),
                time = time.as_str()
            )
        }
    }
}

/// The indicator's tone: neutral while it goes, a warning when it cannot, success once
/// this save has arrived.
fn color(ui: &egui::Ui, delivery: &SaveDelivery) -> egui::Color32 {
    let theme = crate::theme::current(ui.ctx());
    match delivery {
        SaveDelivery::Syncing | SaveDelivery::Synced(None) => ui.visuals().weak_text_color(),
        SaveDelivery::Stuck => theme.text(crate::theme::Swatch::WARNING),
        SaveDelivery::Synced(Some(_)) => theme.text(crate::theme::Swatch::SUCCESS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{english_ctx, render_in, sync_state};
    use sapphire_backend::protocol::SyncStatusResult;

    fn texts(delivery: Option<SaveDelivery>) -> Vec<String> {
        let ctx = english_ctx();
        render_in(&ctx, [400.0, 200.0], |ui| {
            save_indicator(ui, delivery.as_ref());
        })
    }

    fn delivered() -> crate::Delivered {
        crate::Delivered {
            root: "/ws".into(),
            device_name: "laptop".into(),
            at: jiff::Timestamp::now(),
        }
    }

    #[test]
    fn nothing_is_drawn_without_sync() {
        assert!(texts(None).is_empty());
    }

    #[test]
    fn it_says_syncing() {
        let t = texts(Some(SaveDelivery::Syncing));
        assert!(t.iter().any(|s| s == "Saving…"), "{t:?}");
    }

    #[test]
    fn it_says_not_sent() {
        let t = texts(Some(SaveDelivery::Stuck));
        assert!(
            t.iter().any(|s| s == "Not sent — no peer connected"),
            "{t:?}"
        );
    }

    #[test]
    fn it_names_the_peer_once_delivered() {
        let t = texts(Some(SaveDelivery::Synced(Some(delivered()))));
        assert!(
            t.iter().any(|s| s.starts_with("Saved to laptop · ")),
            "{t:?}"
        );
    }

    #[test]
    fn a_stale_save_says_nothing_about_delivery() {
        // Nothing pending and no delivery at or after the save: the weak "saved" word,
        // not a ✓ naming a peer.
        let t = texts(Some(SaveDelivery::Synced(None)));
        assert!(t.iter().any(|s| s == "Saved"), "{t:?}");
        assert!(!t.iter().any(|s| s.contains("laptop")), "{t:?}");
    }

    #[test]
    fn japanese_is_translated_too() {
        let ctx = crate::test_support::japanese_ctx();
        let t = render_in(&ctx, [400.0, 200.0], |ui| {
            save_indicator(ui, Some(&SaveDelivery::Syncing));
        });
        assert!(t.iter().any(|s| s == "保存中…"), "{t:?}");
    }

    #[test]
    fn the_states_come_from_the_workspace() {
        // The indicator reads the same replication state the status bar does.
        assert_eq!(
            SaveDelivery::of(
                &crate::test_support::snapshot_with_sync(sync_state(true, 1)),
                Some(jiff::Timestamp::now()),
                None
            ),
            Some(SaveDelivery::Syncing)
        );
        assert_eq!(
            SaveDelivery::of(
                &crate::test_support::snapshot_with_sync(SyncStatusResult::not_synced()),
                None,
                None
            ),
            None
        );
    }
}
