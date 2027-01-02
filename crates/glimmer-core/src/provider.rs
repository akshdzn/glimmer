use crate::types::{Query, SearchItem};
use std::sync::Arc;

/// Trait implemented by every search source (files, built-in commands, future apps/calc/etc.).
pub trait SearchProvider: Send + Sync {
    fn id(&self) -> &'static str;

    /// Kick off any background indexing or initialization.
    fn start(&self) {}

    /// Return matching items for `query`, scored highest-first.
    fn search(&self, query: &Query) -> Vec<SearchItem>;

    /// Whether this provider is currently building or refreshing its index.
    fn is_indexing(&self) -> bool {
        false
    }
}

/// Holds all active providers and merges their ranked results.
#[derive(Default)]
pub struct ProviderRegistry {
    providers: Vec<Arc<dyn SearchProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<P>(&mut self, provider: Arc<P>)
    where
        P: SearchProvider + 'static,
    {
        self.providers.push(provider);
    }

    pub fn start_all(&self) {
        for provider in &self.providers {
            provider.start();
        }
    }

    pub fn is_indexing(&self) -> bool {
        self.providers.iter().any(|p| p.is_indexing())
    }

    pub fn search(&self, query: &Query) -> Vec<SearchItem> {
        self.search_filtered(query, |_| true)
    }

    pub fn search_filtered<F>(&self, query: &Query, enabled: F) -> Vec<SearchItem>
    where
        F: Fn(&str) -> bool,
    {
        let mut results = Vec::new();
        for provider in &self.providers {
            if enabled(provider.id()) {
                results.extend(provider.search(query));
            }
        }
        results.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        results.truncate(query.limit);
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Action, ItemIcon};

    struct DummyProvider {
        id: &'static str,
        items: Vec<(&'static str, u32)>,
    }

    impl SearchProvider for DummyProvider {
        fn id(&self) -> &'static str {
            self.id
        }

        fn search(&self, _query: &Query) -> Vec<SearchItem> {
            self.items
                .iter()
                .map(|(title, score)| SearchItem {
                    id: format!("{}:{title}", self.id),
                    provider_id: self.id,
                    title: (*title).to_string(),
                    subtitle: String::new(),
                    score: *score,
                    match_indices: Vec::new(),
                    icon: ItemIcon::Command("cmd"),
                    actions: vec![Action::OpenSettings],
                })
                .collect()
        }
    }

    #[test]
    fn merges_sorts_and_caps_results() {
        let mut reg = ProviderRegistry::new();
        reg.register(Arc::new(DummyProvider {
            id: "a",
            items: vec![("low", 10), ("high", 90)],
        }));
        reg.register(Arc::new(DummyProvider {
            id: "b",
            items: vec![("mid", 50), ("top", 100)],
        }));

        let res = reg.search(&Query::new("", 3));
        let titles: Vec<_> = res.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["top", "high", "mid"]);

        let filtered = reg.search_filtered(&Query::new("", 3), |id| id == "a");
        let filtered_titles: Vec<_> = filtered.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(filtered_titles, vec!["high", "low"]);
    }
}
