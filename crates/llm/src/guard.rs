#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostDecision {
    Allow,
    RequireConfirm(String),
}

#[derive(Debug, Clone)]
pub struct PromptCostGuard {
    threshold_tokens: usize,
    cloud_provider: bool,
}

impl PromptCostGuard {
    pub fn new(threshold_tokens: usize, cloud_provider: bool) -> Self {
        Self {
            threshold_tokens,
            cloud_provider,
        }
    }

    pub fn for_cloud_default() -> Self {
        Self::new(5_000, true)
    }

    pub fn for_local_default() -> Self {
        Self::new(usize::MAX, false)
    }

    pub fn check(&self, estimated_tokens: usize) -> CostDecision {
        if self.cloud_provider && estimated_tokens > self.threshold_tokens {
            CostDecision::RequireConfirm(format!(
                "estimated prompt tokens {estimated_tokens} exceed threshold {}",
                self.threshold_tokens
            ))
        } else {
            CostDecision::Allow
        }
    }
}
