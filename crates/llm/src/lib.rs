//! Pluggable LLM providers for pmflow.

pub mod anthropic;
pub mod error;
pub mod factory;
pub mod guard;
pub mod ollama;
pub mod openai;
pub mod provider;
pub mod tokenize;

pub use anthropic::AnthropicProvider;
pub use error::{LlmError, Result};
pub use factory::make_provider;
pub use guard::{CostDecision, PromptCostGuard};
pub use ollama::OllamaProvider;
pub use openai::OpenAiCompatProvider;
pub use provider::{
    ChatChunk, ChatCompletionRequest, ChatCompletionResponse, LlmProvider, Message, ResponseFormat,
    ToolCall, ToolDef,
};
pub use tokenize::{Heuristic4CharsPerToken, Tiktoken, TokenCounter};
