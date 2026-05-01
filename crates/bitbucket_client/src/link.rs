use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TicketSource {
    BranchName,
    SmartCommit,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketRef {
    pub key: String,
    pub source: TicketSource,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrJiraLink {
    pub ticket_key: String,
    pub source: TicketSource,
    pub confidence: f64,
}

pub fn default_ticket_regex() -> Regex {
    Regex::new(r"[A-Z][A-Z0-9_]+-\d+").expect("hardcoded regex is valid")
}

pub fn extract_tickets_from_branch(branch: &str, regex: &Regex) -> Vec<String> {
    regex
        .find_iter(branch)
        .map(|m| m.as_str().to_string())
        .collect()
}

pub fn extract_tickets_from_commit_msg(msg: &str, regex: &Regex) -> Vec<TicketRef> {
    let mut results: Vec<TicketRef> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for cap in regex.find_iter(msg) {
        let key = cap.as_str().to_string();
        if seen.insert(key.clone()) {
            results.push(TicketRef {
                key,
                source: TicketSource::SmartCommit,
            });
        }
    }

    results
}

pub fn link_pr_to_tickets(
    pr_branch: &str,
    commit_messages: &[String],
    branch_regex: &Regex,
) -> Vec<PrJiraLink> {
    let mut links: Vec<PrJiraLink> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for key in extract_tickets_from_branch(pr_branch, branch_regex) {
        if seen.insert(key.clone()) {
            links.push(PrJiraLink {
                ticket_key: key,
                source: TicketSource::BranchName,
                confidence: 1.0,
            });
        }
    }

    for msg in commit_messages {
        for ticket_ref in extract_tickets_from_commit_msg(msg, branch_regex) {
            if seen.insert(ticket_ref.key.clone()) {
                let confidence = match ticket_ref.source {
                    TicketSource::SmartCommit => 0.95,
                    TicketSource::BranchName => 1.0,
                    TicketSource::Manual => 1.0,
                };
                links.push(PrJiraLink {
                    ticket_key: ticket_ref.key,
                    source: ticket_ref.source,
                    confidence,
                });
            }
        }
    }

    links
}
