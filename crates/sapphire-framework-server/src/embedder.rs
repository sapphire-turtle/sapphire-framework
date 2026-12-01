//! This server's embedder (#442, spec §6): what `embed.*` resolves to, and the provider
//! built from it.
//!
//! The model lives in the application, which injects an [`EmbedFactory`]
//! ([`AppServer::embed_factory`](crate::AppServer::embed_factory)); this crate stays free of
//! model dependencies. The models are the workspace's settings, so the vectors of a workspace
//! agree on every device; the switches, the weights' format, their cache and the remote
//! slot's key are the device's. The provider is rebuilt when what they resolve to changes: a
//! write through `config.*`, a change of workspace, or a model another device set, which
//! arrives in the synced `config.toml`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use sapphire_bridge_api::{
    ApiKey, EmbedInfoResult, EmbedNote, LocalModel, ModelSettings, QType, RemoteModel,
};
use sapphire_workspace::{AppContext, EmbedProvider, EmbedSource};

use crate::settings::Settings;

/// How often the settings are looked at beside their own change signal, which a new secret
/// (the remote slot's key) does not raise.
const RELOAD_INTERVAL: Duration = Duration::from_secs(5);

/// The setting holding the remote slot's API key.
const KEY_SETTING: &str = "embed.remote.key";

/// What to embed with: the input of the [`EmbedFactory`].
///
/// Compared with the last one applied, so the provider is rebuilt only when this changes.
/// `Debug` never shows the key ([`ApiKey`] hides it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmbedConfig {
    /// The local slot.
    Local {
        /// Its model.
        model: LocalModel,
        /// How this device holds its weights.
        qtype: QType,
        /// Where its files are cached; `None` is the platform's default.
        cache_dir: Option<PathBuf>,
    },
    /// The remote slot.
    Remote {
        /// Its model.
        model: RemoteModel,
        /// This device's key, if one is stored.
        key: Option<ApiKey>,
    },
}

/// Builds the provider for a resolved configuration. Called again whenever it changes; the
/// context is there for the application's own directories.
pub type EmbedFactory =
    Arc<dyn Fn(&EmbedConfig, &AppContext) -> Option<Arc<dyn EmbedProvider>> + Send + Sync>;

/// Whether this CPU can run the local model in useful time: AVX2 on x86_64. Other
/// architectures count as capable.
fn avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        true
    }
}

/// What the settings say, in the shape [`resolve`] works on.
struct Written {
    models: std::result::Result<ModelSettings, String>,
    local_enabled: Option<bool>,
    remote_enabled: Option<bool>,
    qtype: QType,
    cache_dir: Option<PathBuf>,
    key: Option<ApiKey>,
}

impl Default for Written {
    fn default() -> Self {
        Written {
            models: Ok(ModelSettings::default()),
            local_enabled: None,
            remote_enabled: None,
            qtype: QType::default(),
            cache_dir: None,
            key: None,
        }
    }
}

/// The models the workspace's settings configure: the local slot when `embed.local.model`
/// is set, the remote slot when `embed.remote.endpoint` is. A remote slot with a field
/// missing is an error naming it.
fn models(settings: &Settings) -> std::result::Result<ModelSettings, String> {
    let int = |key: &str| settings.get_as::<i64>(key);
    let defaults = LocalModel::default();
    let local = settings
        .get_as::<String>("embed.local.model")
        .map(|model| LocalModel {
            model,
            dimension: int("embed.local.dimension")
                .and_then(|n| n.try_into().ok())
                .unwrap_or(defaults.dimension),
            max_tokens: int("embed.local.max_tokens")
                .and_then(|n| n.try_into().ok())
                .unwrap_or(defaults.max_tokens),
        });
    let endpoint = settings.get_as::<String>("embed.remote.endpoint");
    let model = settings.get_as::<String>("embed.remote.model");
    let dimension = int("embed.remote.dimension").and_then(|n| u32::try_from(n).ok());
    let remote = match (endpoint, model, dimension) {
        (None, None, None) => None,
        (Some(endpoint), Some(model), Some(dimension)) => Some(RemoteModel {
            endpoint,
            model,
            dimension,
        }),
        (endpoint, model, dimension) => {
            let missing: Vec<&str> = [
                ("endpoint", endpoint.is_none()),
                ("model", model.is_none()),
                ("dimension", dimension.is_none()),
            ]
            .into_iter()
            .filter_map(|(name, missing)| missing.then_some(name))
            .collect();
            return Err(format!("remote: `{}` is required", missing.join("`, `")));
        }
    };
    let models = ModelSettings { local, remote };
    models.validate()?;
    Ok(models)
}

fn read(settings: &Settings) -> Written {
    Written {
        models: models(settings),
        local_enabled: settings.get_as("embed.local.enabled"),
        remote_enabled: settings.get_as("embed.remote.enabled"),
        qtype: settings
            .get_as::<String>("embed.local.qtype")
            .and_then(|q| q.parse().ok())
            .unwrap_or_default(),
        cache_dir: settings
            .get_as::<String>("embed.cache_dir")
            .map(PathBuf::from),
        key: settings.secret(KEY_SETTING).map(ApiKey::new),
    }
}

/// What to embed with, and why nothing does or what it lacks. Remote wins when it is on.
fn resolve(written: Written, avx2: bool) -> (Option<EmbedConfig>, Option<EmbedNote>) {
    let models = match written.models {
        Ok(models) => models,
        Err(why) => return (None, Some(EmbedNote::Invalid(why))),
    };
    if models.is_empty() {
        return (None, Some(EmbedNote::NotConfigured));
    }
    let remote = models
        .remote
        .clone()
        .filter(|_| written.remote_enabled.unwrap_or(true));
    let local = models
        .local
        .clone()
        .filter(|_| written.local_enabled.unwrap_or(avx2));
    match (remote, local) {
        (Some(model), _) => {
            let note = written.key.is_none().then_some(EmbedNote::KeyMissing);
            let key = written.key;
            (Some(EmbedConfig::Remote { model, key }), note)
        }
        (None, Some(model)) => (
            Some(EmbedConfig::Local {
                model,
                qtype: written.qtype,
                cache_dir: written.cache_dir,
            }),
            None,
        ),
        (None, None) => {
            let auto = models.remote.is_none() && written.local_enabled.is_none();
            (
                None,
                Some(if auto && !avx2 {
                    EmbedNote::NoAvx2
                } else {
                    EmbedNote::DisabledOnDevice
                }),
            )
        }
    }
}

/// The server's embedding: the provider in use, and what it was built from.
pub(crate) struct Embedding {
    ctx: &'static AppContext,
    /// `None` for an application without embedding, or with a fixed provider.
    factory: Option<EmbedFactory>,
    /// Whether the provider was given, and is never replaced by the settings.
    fixed: bool,
    settings: Option<Settings>,
    avx2: bool,
    provider: RwLock<Option<Arc<dyn EmbedProvider>>>,
    /// The configuration `provider` was built from. Held across a reload, so two reloads
    /// never build twice.
    applied: Mutex<Option<EmbedConfig>>,
    note: Mutex<Option<EmbedNote>>,
}

impl Embedding {
    pub(crate) fn new(
        ctx: &'static AppContext,
        factory: Option<EmbedFactory>,
        fixed: Option<Arc<dyn EmbedProvider>>,
        settings: Option<Settings>,
    ) -> Embedding {
        Embedding {
            ctx,
            factory,
            fixed: fixed.is_some(),
            settings,
            avx2: avx2(),
            provider: RwLock::new(fixed),
            applied: Mutex::new(None),
            note: Mutex::new(None),
        }
    }

    /// The provider in use now.
    fn provider(&self) -> Option<Arc<dyn EmbedProvider>> {
        self.provider
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// This embedding as a workspace's source.
    pub(crate) fn source(self: &Arc<Self>) -> EmbedSource {
        let embedding = Arc::clone(self);
        Arc::new(move || embedding.provider())
    }

    /// What `embed.info` answers.
    pub(crate) fn info(&self) -> EmbedInfoResult {
        let provider = self.provider();
        let model = provider.as_ref().and_then(|p| p.info());
        EmbedInfoResult {
            enabled: model.is_some(),
            model,
            loaded: provider.is_some_and(|p| p.loaded()),
            note: self.note.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }

    /// Resolve the settings again, and rebuild the provider if what they resolve to changed.
    /// Whether it did.
    pub(crate) fn reload(&self) -> bool {
        let (false, Some(factory), Some(settings)) = (self.fixed, &self.factory, &self.settings)
        else {
            return false;
        };
        let mut applied = self.applied.lock().unwrap_or_else(|e| e.into_inner());
        let (config, note) = resolve(read(settings), self.avx2);
        let off = note
            .as_ref()
            .map_or_else(|| "no model".to_owned(), ToString::to_string);
        let noted = std::mem::replace(
            &mut *self.note.lock().unwrap_or_else(|e| e.into_inner()),
            note,
        );
        if *applied == config {
            // Off at the start, or off for another reason now.
            if config.is_none() && noted != *self.note.lock().unwrap_or_else(|e| e.into_inner()) {
                tracing::info!("embedding is off: {off}");
            }
            return false;
        }
        let provider = config.as_ref().and_then(|c| factory(c, self.ctx));
        match (&config, &provider) {
            (Some(EmbedConfig::Local { model, qtype, .. }), Some(_)) => {
                tracing::info!(
                    "embedding with the local model {} ({} dimensions, {qtype})",
                    model.model,
                    model.dimension
                );
                if qtype.is_quantized() && !QType::FAST_QUANTIZED {
                    tracing::warn!(
                        "this build has no AVX2, so {qtype} runs on scalar code, more than ten \
                         times slower than f16 (the default)"
                    );
                }
            }
            (Some(EmbedConfig::Remote { model, .. }), Some(_)) => tracing::info!(
                "embedding with the remote model {} at {} ({} dimensions)",
                model.model,
                model.endpoint,
                model.dimension
            ),
            (Some(_), None) => tracing::warn!(
                "this application cannot build the configured embedding model; embedding is off"
            ),
            (None, _) => tracing::info!("embedding is off: {off}"),
        }
        // Callers holding the old provider finish with it; the last one drops it, which ends
        // its worker and unloads a local model.
        *self.provider.write().unwrap_or_else(|e| e.into_inner()) = provider;
        *applied = config;
        true
    }

    /// Follow the settings for as long as the server serves, calling `changed` after each
    /// reload that replaced the provider.
    pub(crate) async fn watch(self: Arc<Self>, changed: impl Fn()) {
        let Some(settings) = self.settings.clone() else {
            return;
        };
        let mut signal = settings.changed();
        let mut tick = tokio::time::interval(RELOAD_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                // The sender is in `settings`, which this task holds: it never closes.
                _ = signal.changed() => {}
            }
            if self.reload() {
                changed();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local() -> LocalModel {
        LocalModel::default()
    }

    fn remote() -> RemoteModel {
        RemoteModel {
            endpoint: "http://127.0.0.1:9".into(),
            model: "m".into(),
            dimension: 8,
        }
    }

    fn written(local: Option<LocalModel>, remote: Option<RemoteModel>) -> Written {
        Written {
            models: Ok(ModelSettings { local, remote }),
            ..Written::default()
        }
    }

    #[test]
    fn no_model_is_not_configured() {
        let (config, note) = resolve(written(None, None), true);
        assert!(config.is_none());
        assert_eq!(note, Some(EmbedNote::NotConfigured));
    }

    #[test]
    fn the_remote_slot_wins_and_says_when_its_key_is_missing() {
        let (config, note) = resolve(written(Some(local()), Some(remote())), true);
        assert!(matches!(
            config,
            Some(EmbedConfig::Remote { key: None, .. })
        ));
        assert_eq!(note, Some(EmbedNote::KeyMissing));
        let with_key = Written {
            key: Some(ApiKey::new("k")),
            ..written(None, Some(remote()))
        };
        let (config, note) = resolve(with_key, true);
        assert!(matches!(
            config,
            Some(EmbedConfig::Remote { key: Some(_), .. })
        ));
        assert_eq!(note, None);
    }

    #[test]
    fn the_local_slot_is_off_without_avx2_unless_switched_on() {
        let (config, note) = resolve(written(Some(local()), None), false);
        assert!(config.is_none());
        assert_eq!(note, Some(EmbedNote::NoAvx2));
        let on = Written {
            local_enabled: Some(true),
            ..written(Some(local()), None)
        };
        assert!(matches!(
            resolve(on, false),
            (Some(EmbedConfig::Local { .. }), None)
        ));
    }

    #[test]
    fn a_remote_slot_switched_off_leaves_the_local_one() {
        let off = Written {
            remote_enabled: Some(false),
            ..written(Some(local()), Some(remote()))
        };
        assert!(matches!(
            resolve(off, true).0,
            Some(EmbedConfig::Local { .. })
        ));
        let both_off = Written {
            remote_enabled: Some(false),
            local_enabled: Some(false),
            ..written(Some(local()), Some(remote()))
        };
        assert_eq!(resolve(both_off, true).1, Some(EmbedNote::DisabledOnDevice));
    }

    /// A provider that only names its model.
    struct Named(String, u32);

    #[async_trait::async_trait]
    impl EmbedProvider for Named {
        fn info(&self) -> Option<sapphire_bridge_api::EmbedModelInfo> {
            Some(sapphire_bridge_api::EmbedModelInfo {
                model: self.0.clone(),
                dimension: self.1,
                template_version: 0,
                revision: None,
                max_tokens: None,
                images: false,
            })
        }
        fn loaded(&self) -> bool {
            true
        }
        async fn embed(&self, _: Vec<String>) -> std::result::Result<Vec<Vec<f32>>, String> {
            Err("not here".to_owned())
        }
    }

    /// From the files to the provider: the workspace's model, the device's key, and a change
    /// of either.
    #[test]
    fn the_provider_follows_the_workspaces_model_and_the_devices_key() {
        use crate::selection::{Selection, SelectionFile};

        static CTX: AppContext = AppContext::new("embedtest");
        let tmp = tempfile::tempdir().unwrap();
        CTX.set_config_dir(tmp.path().join("config"));
        CTX.set_data_dir(tmp.path().join("data"));
        CTX.set_cache_dir(tmp.path().join("cache"));
        std::fs::create_dir_all(tmp.path().join("config/secrets")).unwrap();
        let root = tmp.path().join("notes");
        let file = root.join(".embedtest/config.toml");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        SelectionFile::for_app(&CTX)
            .save(&Selection { root, sync: false })
            .unwrap();
        let settings = Settings::load(&CTX, Arc::new(())).unwrap();
        let keys = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&keys);
        let factory: EmbedFactory = Arc::new(move |config, _| {
            let EmbedConfig::Remote { model, key } = config else {
                return None;
            };
            seen.lock()
                .unwrap()
                .push(key.as_ref().map(|k| k.expose().to_owned()));
            Some(Arc::new(Named(model.model.clone(), model.dimension)) as Arc<dyn EmbedProvider>)
        });
        let embedding = Arc::new(Embedding::new(
            &CTX,
            Some(factory),
            None,
            Some(settings.clone()),
        ));
        assert!(!embedding.reload(), "nothing is configured");
        assert_eq!(embedding.info().note, Some(EmbedNote::NotConfigured));

        // A model set on another device arrives in the synced file.
        std::fs::write(
            &file,
            "[embed.remote]\nendpoint = \"http://127.0.0.1:9\"\nmodel = \"m\"\ndimension = 8\n",
        )
        .unwrap();
        settings.refresh().unwrap();
        assert!(embedding.reload());
        let info = embedding.info();
        assert!(info.enabled);
        assert_eq!(info.model.unwrap().model, "m");
        assert_eq!(info.note, Some(EmbedNote::KeyMissing));
        assert!(!embedding.reload(), "unchanged settings rebuild nothing");

        // The key alone rebuilds it.
        std::fs::write(tmp.path().join("config/secrets/embed.remote.key"), "k\n").unwrap();
        assert!(embedding.reload());
        assert_eq!(embedding.info().note, None);
        assert_eq!(*keys.lock().unwrap(), vec![None, Some("k".to_owned())]);

        // A half-written model turns embedding off, and says why.
        std::fs::write(&file, "[embed.remote]\nendpoint = \"http://127.0.0.1:9\"\n").unwrap();
        settings.refresh().unwrap();
        assert!(embedding.reload());
        let info = embedding.info();
        assert!(!info.enabled);
        assert!(
            matches!(&info.note, Some(EmbedNote::Invalid(why)) if why.contains("`model`")),
            "{:?}",
            info.note
        );
    }
}
