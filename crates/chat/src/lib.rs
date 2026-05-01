//! Chat pipeline for pmflow.

pub mod commands;
pub mod executor;
pub mod history;
pub mod router;
pub mod summarizer;

pub use commands::{
    CommandOutcome, CommandRegistry, PluginCommand, SlashCommand, SlashCommandAction,
};
pub use executor::{execute, ExecutionResult};
pub use history::{ChatHistory, ChatMessage, HistoryEntry, InMemoryHistory, SqliteHistory};
pub use router::{plan, ChatReply, ChatRouter, ContextAssembler, ContextDepth, QueryPlan};
pub use summarizer::{summarize, CostConfirmation, Summary};

pub use router::{Filter, Intent, SprintRef, TimeRange};
