use anyhow::{anyhow, Result};
use pmflow_llm::{ChatCompletionRequest, LlmProvider, Message, PromptCostGuard};
use serde::{Deserialize, Serialize};

use crate::executor::ExecutionResult;
use crate::router::{ContextDepth, QueryPlan};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CostConfirmation {
    NotRequired,
    Required(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub text: String,
    pub cost_confirmation: CostConfirmation,
}

pub async fn summarize(
    plan: &QueryPlan,
    result: &ExecutionResult,
    llm: &dyn LlmProvider,
    depth: ContextDepth,
) -> Result<String> {
    summarize_checked(
        plan,
        result,
        llm,
        depth,
        &PromptCostGuard::for_local_default(),
        false,
    )
    .await
    .map(|summary| summary.text)
}

pub async fn summarize_checked(
    plan: &QueryPlan,
    result: &ExecutionResult,
    llm: &dyn LlmProvider,
    depth: ContextDepth,
    guard: &PromptCostGuard,
    confirmed: bool,
) -> Result<Summary> {
    let payload = serde_json::to_string_pretty(&serde_json::json!({
        "plan": plan,
        "result": result,
    }))?;
    let estimated_tokens = estimate_tokens(&payload);
    if !confirmed {
        if let pmflow_llm::CostDecision::RequireConfirm(reason) = guard.check(estimated_tokens) {
            return Ok(Summary {
                text: String::new(),
                cost_confirmation: CostConfirmation::Required(reason),
            });
        }
    }

    let instruction = match depth {
        ContextDepth::Minimal => "Answer in one concise sentence. Do not include extra context.",
        ContextDepth::Standard => "Answer concisely and include key facts.",
        ContextDepth::Full => "Answer with key facts, supporting context, caveats, and next steps.",
    };

    let response = llm
        .complete(ChatCompletionRequest::new(
            llm.model(),
            vec![
                Message::new(
                    "system",
                    format!("Summarize pmflow cache results. {instruction}"),
                ),
                Message::new("user", payload),
            ],
        ))
        .await?;

    if response.message.content.trim().is_empty() {
        return Err(anyhow!("LLM returned an empty summary"));
    }

    Ok(Summary {
        text: response.message.content,
        cost_confirmation: CostConfirmation::NotRequired,
    })
}

fn estimate_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}
