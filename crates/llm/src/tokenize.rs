use tiktoken_rs::{cl100k_base, CoreBPE};

use crate::provider::Message;
use crate::{LlmError, Result};

pub trait TokenCounter: Send + Sync {
    fn count_tokens(&self, messages: &[Message]) -> usize;
}

pub struct Tiktoken {
    bpe: CoreBPE,
}

impl Tiktoken {
    pub fn new() -> Result<Self> {
        let bpe = cl100k_base().map_err(|e| LlmError::Tokenizer(e.to_string()))?;
        Ok(Self { bpe })
    }
}

impl TokenCounter for Tiktoken {
    fn count_tokens(&self, messages: &[Message]) -> usize {
        messages
            .iter()
            .map(|message| {
                self.bpe.encode_ordinary(&message.role).len()
                    + self.bpe.encode_ordinary(&message.content).len()
                    + 4
            })
            .sum()
    }
}

pub struct Heuristic4CharsPerToken;

impl TokenCounter for Heuristic4CharsPerToken {
    fn count_tokens(&self, messages: &[Message]) -> usize {
        let total_chars: usize = messages
            .iter()
            .map(|message| message.role.chars().count() + message.content.chars().count())
            .sum();
        total_chars / 4
    }
}
