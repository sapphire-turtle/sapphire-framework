//! The embedding hook: what computes vectors for an open workspace, without this crate
//! knowing any model.
//!
//! The app server builds an [`EmbedProvider`] from its settings and hands the workspace an
//! [`EmbedSource`], asked for the provider of the moment: the provider is replaced when the
//! settings change. A workspace without a source has no embedder, and searches its full
//! text only.

use std::sync::Arc;

use sapphire_bridge_api::EmbedModelInfo;
use sapphire_retrieve::{Embedder, Error, Result};

/// Computes embeddings.
#[async_trait::async_trait]
pub trait EmbedProvider: Send + Sync {
    /// `None` when embedding is off.
    fn info(&self) -> Option<EmbedModelInfo>;
    /// Whether the model is in memory now (REST providers: always true).
    fn loaded(&self) -> bool;
    /// One vector per text, in order. An `Err` reaches the caller as its message.
    async fn embed(&self, texts: Vec<String>) -> std::result::Result<Vec<Vec<f32>>, String>;
    /// One vector per image (a file's bytes), in order, in the texts' space. Called only
    /// when [`info`](Self::info) says the model embeds images.
    async fn embed_images(
        &self,
        images: Vec<Vec<u8>>,
    ) -> std::result::Result<Vec<Vec<f32>>, String> {
        let _ = images;
        Err("this model cannot embed images".to_owned())
    }
}

/// The provider in use now; `None` while embedding is off.
pub type EmbedSource = Arc<dyn Fn() -> Option<Arc<dyn EmbedProvider>> + Send + Sync>;

/// An [`Embedder`] over a provider, for the model the vector store is configured for.
pub(crate) struct ProviderEmbedder {
    provider: Arc<dyn EmbedProvider>,
    info: EmbedModelInfo,
}

impl ProviderEmbedder {
    pub(crate) fn new(provider: Arc<dyn EmbedProvider>, info: EmbedModelInfo) -> ProviderEmbedder {
        ProviderEmbedder { provider, info }
    }

    /// Run `call` to its end, from any thread.
    ///
    /// On a thread of its own with a runtime of its own: the caller may be a runtime's
    /// worker, where blocking on another future panics. A thread per request is nothing
    /// beside an embedding.
    fn run<F>(&self, call: F) -> Result<Vec<Vec<f32>>>
    where
        F: Future<Output = std::result::Result<Vec<Vec<f32>>, String>> + Send,
    {
        let vectors = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())?
                        .block_on(call)
                })
                .join()
                .unwrap_or_else(|_| Err("the embedding provider panicked".to_owned()))
        })
        .map_err(Error::Embed)?;
        // A provider that switched models meanwhile: these vectors cannot be compared with
        // the stored ones. The next refresh reconfigures the store.
        let now = self.provider.info();
        if now.as_ref().map(|i| (&i.model, i.dimension))
            != Some((&self.info.model, self.info.dimension))
        {
            return Err(Error::Embed(format!(
                "the embedding model is no longer {} ({} dimensions)",
                self.info.model, self.info.dimension
            )));
        }
        Ok(vectors)
    }
}

impl Embedder for ProviderEmbedder {
    fn embed_texts(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        self.run(
            self.provider
                .embed(texts.iter().map(|t| (*t).to_owned()).collect()),
        )
    }

    fn images(&self) -> bool {
        self.info.images
    }

    fn embed_images(&self, images: &[&[u8]]) -> Result<Vec<Vec<f32>>> {
        if images.is_empty() {
            return Ok(Vec::new());
        }
        self.run(
            self.provider
                .embed_images(images.iter().map(|i| i.to_vec()).collect()),
        )
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Mutex;

    use super::*;

    /// A provider of a model the test changes. Its vectors are `[index, text length, 0…]`.
    pub(crate) struct FakeProvider(Mutex<Option<EmbedModelInfo>>);

    impl FakeProvider {
        pub(crate) fn new(model: &str, dimension: u32) -> Arc<FakeProvider> {
            Arc::new(FakeProvider(Mutex::new(Some(model_info(model, dimension)))))
        }

        pub(crate) fn set(&self, info: Option<EmbedModelInfo>) {
            *self.0.lock().unwrap() = info;
        }

        /// A source that always answers this provider.
        pub(crate) fn source(self: &Arc<Self>) -> EmbedSource {
            let provider = Arc::clone(self);
            Arc::new(move || Some(Arc::clone(&provider) as Arc<dyn EmbedProvider>))
        }
    }

    pub(crate) fn model_info(model: &str, dimension: u32) -> EmbedModelInfo {
        EmbedModelInfo {
            model: model.to_owned(),
            dimension,
            template_version: 1,
            revision: None,
            max_tokens: None,
            images: false,
        }
    }

    #[async_trait::async_trait]
    impl EmbedProvider for FakeProvider {
        fn info(&self) -> Option<EmbedModelInfo> {
            self.0.lock().unwrap().clone()
        }
        fn loaded(&self) -> bool {
            true
        }
        async fn embed(&self, texts: Vec<String>) -> std::result::Result<Vec<Vec<f32>>, String> {
            // Needs a runtime's timer, as a real provider may.
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            let dimension = self.info().ok_or("off")?.dimension as usize;
            Ok(texts
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let mut v = vec![0.0; dimension];
                    v[0] = i as f32;
                    v[1] = t.len() as f32;
                    v
                })
                .collect())
        }
    }

    fn embedder(provider: &Arc<FakeProvider>) -> ProviderEmbedder {
        let info = provider.info().unwrap();
        ProviderEmbedder::new(Arc::clone(provider) as Arc<dyn EmbedProvider>, info)
    }

    #[test]
    fn texts_are_embedded_in_order_outside_a_runtime() {
        let provider = FakeProvider::new("m", 2);
        let vectors = embedder(&provider).embed_texts(&["a", "bbb"]).unwrap();
        assert_eq!(vectors, vec![vec![0.0, 1.0], vec![1.0, 3.0]]);
    }

    #[tokio::test]
    async fn embedding_works_from_a_runtimes_own_thread() {
        let provider = FakeProvider::new("m", 2);
        assert_eq!(embedder(&provider).embed_texts(&["a"]).unwrap().len(), 1);
    }

    #[test]
    fn vectors_of_another_model_are_an_error() {
        let provider = FakeProvider::new("m", 2);
        let embedder = embedder(&provider);
        provider.set(Some(model_info("other", 2)));
        let err = embedder.embed_texts(&["a"]).unwrap_err();
        assert!(err.to_string().contains("no longer m"), "{err}");
    }
}
