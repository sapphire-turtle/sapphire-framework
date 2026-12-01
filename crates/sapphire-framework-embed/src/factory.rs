//! Builds an app server's embedding service from the resolved settings, through the
//! [`sapphire_framework_server::EmbedProvider`] hook.

use std::path::PathBuf;
use std::sync::Arc;

use crate::EmbedService;
use sapphire_bridge_api::EmbedModelInfo;
use sapphire_framework_server::{EmbedConfig, EmbedFactory, EmbedProvider};
use sapphire_framework_workspace::AppContext;

/// Adapts the embedding service to the server's hook.
pub struct ServiceProvider(EmbedService);

#[async_trait::async_trait]
impl EmbedProvider for ServiceProvider {
    fn info(&self) -> Option<EmbedModelInfo> {
        let i = self.0.info();
        Some(EmbedModelInfo {
            model: i.model,
            dimension: i.dimension,
            template_version: i.template_version,
            revision: None,
            max_tokens: i.max_tokens,
            images: i.images,
        })
    }

    fn loaded(&self) -> bool {
        self.0.loaded()
    }

    async fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, String> {
        self.0.embed(texts).await.map_err(|e| e.to_string())
    }

    async fn embed_images(&self, images: Vec<Vec<u8>>) -> Result<Vec<Vec<f32>>, String> {
        self.0.embed_images(images).await.map_err(|e| e.to_string())
    }
}

/// Where the local model's files are cached unless this device's settings say otherwise.
///
/// A phone's app has a cache of its own. Elsewhere it is Hugging Face's, so the model is on
/// disk once for every app, and for the user's other tools.
fn model_cache(ctx: &AppContext) -> PathBuf {
    let own = || ctx.cache_dir().join("models");
    if cfg!(any(target_os = "android", target_os = "ios")) {
        return own();
    }
    hub_cache(|name| std::env::var_os(name), std::env::home_dir()).unwrap_or_else(own)
}

/// Hugging Face's cache: `HF_HUB_CACHE`, else `HF_HOME/hub`, else
/// `~/.cache/huggingface/hub`.
fn hub_cache(
    env: impl Fn(&str) -> Option<std::ffi::OsString>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    let var = |name| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    var("HF_HUB_CACHE")
        .or_else(|| var("HF_HOME").map(|d| d.join("hub")))
        .or_else(|| home.map(|d| d.join(".cache").join("huggingface").join("hub")))
}

/// The factory an application passes to
/// [`AppServer::embed_factory`](sapphire_framework_server::AppServer::embed_factory): one
/// service per configuration. The server calls it again whenever the settings resolve to
/// something else.
pub fn factory() -> EmbedFactory {
    Arc::new(|config, ctx| {
        let service = match config {
            EmbedConfig::Local {
                model,
                qtype,
                cache_dir,
            } => EmbedService::local(
                model,
                *qtype,
                cache_dir.clone().unwrap_or_else(|| model_cache(ctx)),
            ),
            EmbedConfig::Remote { model, key } => EmbedService::remote(model, key.clone()),
        };
        Some(Arc::new(ServiceProvider(service)) as Arc<dyn EmbedProvider>)
    })
}

#[cfg(test)]
mod tests {
    use sapphire_bridge_api::{ApiKey, LocalModel, QType, RemoteModel};

    use super::*;

    fn build(config: &EmbedConfig) -> Arc<dyn EmbedProvider> {
        static CTX: AppContext = AppContext::new("embed-factory-test");
        factory()(config, &CTX).expect("a provider")
    }

    #[test]
    fn the_remote_slot_gives_a_rest_provider() {
        let p = build(&EmbedConfig::Remote {
            model: RemoteModel {
                endpoint: "http://127.0.0.1:9".into(),
                model: "m".into(),
                dimension: 8,
            },
            key: Some(ApiKey::new("k")),
        });
        let info = p.info().unwrap();
        assert_eq!((info.model.as_str(), info.dimension), ("m", 8));
        assert!(!p.loaded(), "nothing is loaded before the first request");
    }

    #[test]
    fn the_local_slot_reports_its_model_without_loading_it() {
        let p = build(&EmbedConfig::Local {
            model: LocalModel {
                dimension: 512,
                ..LocalModel::default()
            },
            qtype: QType::default(),
            cache_dir: Some("/nowhere".into()),
        });
        assert_eq!(p.info().unwrap().dimension, 512);
        assert!(!p.loaded());
    }

    #[test]
    fn the_model_is_cached_where_hugging_face_caches() {
        let home = || Some(PathBuf::from("/home/u"));
        let none = |_: &str| None;
        assert_eq!(
            hub_cache(none, home()),
            Some(PathBuf::from("/home/u/.cache/huggingface/hub"))
        );
        let hf_home = |n: &str| (n == "HF_HOME").then(|| "/hf".into());
        assert_eq!(hub_cache(hf_home, home()), Some(PathBuf::from("/hf/hub")));
        let both = |n: &str| match n {
            "HF_HOME" => Some("/hf".into()),
            "HF_HUB_CACHE" => Some("/cache".into()),
            _ => None,
        };
        assert_eq!(hub_cache(both, home()), Some(PathBuf::from("/cache")));
        assert_eq!(hub_cache(none, None), None);
    }
}
