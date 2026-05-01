use std::collections::BTreeMap;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

use crate::history::ChatHistory;
use crate::router::ContextDepth;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlashCommandAction {
    Help,
    Projects,
    Sprint,
    Clear,
    SetDepth(ContextDepth),
    SetLlm(String),
    Refresh,
    Snooze {
        rule_id: String,
        ticket: String,
        duration: String,
    },
    Ack {
        rule_id: String,
        ticket: String,
    },
    Plugin {
        name: String,
        args: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlashCommand {
    pub raw: String,
    pub action: SlashCommandAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandOutcome {
    Handled(String),
    Routed(SlashCommand),
    NotCommand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCommand {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct CommandRegistry {
    plugin_commands: BTreeMap<String, PluginCommand>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_plugin_command(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<()> {
        let command = PluginCommand {
            name: name.into(),
            description: description.into(),
        };
        if !command.name.starts_with('/') {
            return Err(anyhow!("plugin command must start with /"));
        }
        self.plugin_commands.insert(command.name.clone(), command);
        Ok(())
    }

    pub fn parse(&self, input: &str) -> Result<Option<SlashCommand>> {
        if !input.trim_start().starts_with('/') {
            return Ok(None);
        }
        let raw = input.trim().to_owned();
        let parts = raw.split_whitespace().collect::<Vec<_>>();
        let name = parts.first().copied().unwrap_or_default();
        let args = &parts[1..];
        let action = match name {
            "/help" => SlashCommandAction::Help,
            "/projects" => SlashCommandAction::Projects,
            "/sprint" => SlashCommandAction::Sprint,
            "/clear" => SlashCommandAction::Clear,
            "/depth" => SlashCommandAction::SetDepth(parse_depth(args.first().copied())?),
            "/llm" => SlashCommandAction::SetLlm(
                args.first()
                    .ok_or_else(|| anyhow!("/llm requires provider name"))?
                    .to_string(),
            ),
            "/refresh" => SlashCommandAction::Refresh,
            "/snooze" => {
                if args.len() != 3 {
                    return Err(anyhow!("/snooze requires <rule_id> <ticket> <duration>"));
                }
                SlashCommandAction::Snooze {
                    rule_id: args[0].to_owned(),
                    ticket: args[1].to_owned(),
                    duration: args[2].to_owned(),
                }
            }
            "/ack" => {
                if args.len() != 2 {
                    return Err(anyhow!("/ack requires <rule_id> <ticket>"));
                }
                SlashCommandAction::Ack {
                    rule_id: args[0].to_owned(),
                    ticket: args[1].to_owned(),
                }
            }
            plugin if self.plugin_commands.contains_key(plugin) => SlashCommandAction::Plugin {
                name: plugin.to_owned(),
                args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            },
            other => return Err(anyhow!("unknown slash command: {other}")),
        };
        Ok(Some(SlashCommand { raw, action }))
    }

    pub async fn handle_builtin(
        &self,
        command: &SlashCommand,
        session_id: &str,
        history: &dyn ChatHistory,
    ) -> Result<CommandOutcome> {
        match &command.action {
            SlashCommandAction::Help => Ok(CommandOutcome::Handled(self.help_text())),
            SlashCommandAction::Clear => {
                history.clear(session_id).await?;
                Ok(CommandOutcome::Handled("chat history cleared".to_owned()))
            }
            SlashCommandAction::SetDepth(depth) => Ok(CommandOutcome::Handled(format!(
                "context depth set to {}",
                depth_name(*depth)
            ))),
            SlashCommandAction::Plugin { .. }
            | SlashCommandAction::Projects
            | SlashCommandAction::Sprint
            | SlashCommandAction::SetLlm(_)
            | SlashCommandAction::Refresh
            | SlashCommandAction::Snooze { .. }
            | SlashCommandAction::Ack { .. } => Ok(CommandOutcome::Routed(command.clone())),
        }
    }

    pub fn help_text(&self) -> String {
        let mut lines = vec![
            "/help - Show chat help".to_owned(),
            "/projects - List cached projects".to_owned(),
            "/sprint - Show active sprint".to_owned(),
            "/clear - Clear chat history".to_owned(),
            "/depth <minimal|standard|full> - Set context depth".to_owned(),
            "/llm <provider> - Select LLM provider".to_owned(),
            "/refresh - Refresh project cache".to_owned(),
            "/snooze <rule_id> <ticket> <duration> - Snooze alert".to_owned(),
            "/ack <rule_id> <ticket> - Acknowledge alert".to_owned(),
        ];
        lines.extend(
            self.plugin_commands
                .values()
                .map(|command| format!("{} - {}", command.name, command.description)),
        );
        lines.join("\n")
    }
}

fn parse_depth(value: Option<&str>) -> Result<ContextDepth> {
    match value {
        Some("minimal") => Ok(ContextDepth::Minimal),
        Some("standard") => Ok(ContextDepth::Standard),
        Some("full") => Ok(ContextDepth::Full),
        Some(other) => Err(anyhow!("unsupported depth: {other}")),
        None => Err(anyhow!("/depth requires minimal, standard, or full")),
    }
}

fn depth_name(depth: ContextDepth) -> &'static str {
    match depth {
        ContextDepth::Minimal => "minimal",
        ContextDepth::Standard => "standard",
        ContextDepth::Full => "full",
    }
}
