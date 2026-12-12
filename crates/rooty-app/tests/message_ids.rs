//! Every message id the models hand to the UI exists in the English catalogue.
#![allow(clippy::unwrap_used)]

use rooty_app::i18n::I18n;
use rooty_app::metrics_controls::ControlError;
use rooty_metrics::registry::REGISTRY;
use rooty_metrics::resolve::CapExceeded;
use rooty_metrics::state::{Category, DisplayLabel};
use rooty_settings::history::{EndReason, Failure};
use rooty_settings::profiles::ProfileError;
use rooty_settings::themes::ImportError;
use rooty_ssh::discover::Discovery;
use rooty_ssh::host_keys::KeyState;
use rooty_terminal::core::session::ReconnectBlocked;

#[test]
fn model_message_ids_exist() {
    let i18n = I18n::new(Some("en-US")).unwrap();
    let mut ids: Vec<&str> = vec![
        "tab-connecting",
        "tab-disconnected",
        "tab-host-not-in-config",
        "host-key-off",
        "host-key-accept-new",
        ReconnectBlocked::StillRunning.message_id(),
        ReconnectBlocked::HostNotInConfig.message_id(),
    ];
    ids.extend(
        [
            KeyState::NotTrusted,
            KeyState::Changed(rooty_ssh::host_keys::ChangedKey::default()),
        ]
        .iter()
        .filter_map(KeyState::marker_id),
    );
    ids.extend(
        [
            Discovery::NotFound,
            Discovery::TooOld {
                program: "ssh".into(),
                version: (7, 9),
            },
            Discovery::Unrecognized {
                output: String::new(),
                program: "ssh".into(),
            },
        ]
        .iter()
        .filter_map(Discovery::banner_id),
    );
    ids.extend(
        [
            ProfileError::BadName,
            ProfileError::Taken,
            ProfileError::Unknown,
            ProfileError::IsDefault,
            ProfileError::BadFontSize,
        ]
        .iter()
        .map(ProfileError::message_id),
    );
    let theme = [
        ImportError::UnknownExtension,
        ImportError::TooLarge,
        ImportError::Parse(String::new()),
        ImportError::Missing(String::new()),
        ImportError::BadColor(String::new()),
    ];
    ids.extend(theme.iter().map(|e| e.message().0));
    let ends = [
        EndReason::Running,
        EndReason::UserClosed,
        EndReason::RemoteDisconnect,
        EndReason::NetworkLost,
        EndReason::EndedUnexpectedly,
        EndReason::Failed(Failure::Unreachable),
        EndReason::Failed(Failure::AuthRejected),
        EndReason::Failed(Failure::HostKeyChanged),
        EndReason::Failed(Failure::HostKeyRejected),
        EndReason::Failed(Failure::SshMissing),
        EndReason::Failed(Failure::Other),
    ];
    ids.extend(ends.iter().map(|e| e.message_id()));
    for id in ids {
        assert!(i18n.has(id), "missing message: {id}");
    }
}

#[test]
fn metrics_message_ids_exist() {
    let i18n = I18n::new(Some("en-US")).unwrap();
    let mut ids: Vec<&str> = Vec::new();
    ids.extend(
        [
            Category::HostKeyChanged,
            Category::Unreachable,
            Category::OverThreshold,
            Category::NeedsAttention,
            Category::Stale,
            Category::Ok,
            Category::Unavailable,
            Category::Off,
        ]
        .into_iter()
        .map(Category::message_id),
    );
    ids.extend(
        [
            DisplayLabel::ReducedOnBattery,
            DisplayLabel::PausedLowPower,
            DisplayLabel::PausedByUser,
        ]
        .into_iter()
        .map(DisplayLabel::message_id),
    );
    let refusals = [
        ControlError::TooManyHosts(CapExceeded {
            limit: 500,
            enabled: 499,
            would_be: 501,
        }),
        ControlError::IntervalTooShort,
        ControlError::ThresholdOutOfRange,
        ControlError::NoGroupThresholds,
        ControlError::ProbesOutOfRange,
    ];
    ids.extend(refusals.iter().map(ControlError::message_id));
    ids.extend(REGISTRY.iter().map(|k| k.label_id()));
    for id in ids {
        assert!(i18n.has(id), "missing message: {id}");
    }
}
