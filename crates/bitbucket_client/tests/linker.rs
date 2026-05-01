use pmflow_bitbucket_client::{
    default_ticket_regex, extract_tickets_from_branch, extract_tickets_from_commit_msg,
    link_pr_to_tickets, TicketSource,
};

#[test]
fn linker_branch_single_ticket() {
    let re = default_ticket_regex();
    let tickets = extract_tickets_from_branch("feat/PROJ-123-add-login", &re);
    assert_eq!(tickets, vec!["PROJ-123"]);
}

#[test]
fn linker_branch_lowercase_no_match() {
    let re = default_ticket_regex();
    let tickets = extract_tickets_from_branch("bugfix/proj-456", &re);
    assert!(
        tickets.is_empty(),
        "lowercase project key should not match: got {tickets:?}"
    );
}

#[test]
fn linker_branch_multi_ticket() {
    let re = default_ticket_regex();
    let tickets = extract_tickets_from_branch("feat/PROJ-123-PROJ-124-multi", &re);
    assert_eq!(tickets, vec!["PROJ-123", "PROJ-124"]);
}

#[test]
fn linker_branch_no_ticket() {
    let re = default_ticket_regex();
    let tickets = extract_tickets_from_branch("random-branch", &re);
    assert!(tickets.is_empty());
}

#[test]
fn linker_commit_smart_commit_hash_prefix() {
    let re = default_ticket_regex();
    let refs = extract_tickets_from_commit_msg("Fix #PROJ-789 closes #PROJ-790", &re);
    let keys: Vec<_> = refs.iter().map(|r| r.key.as_str()).collect();
    assert!(keys.contains(&"PROJ-789"), "expected PROJ-789 in {keys:?}");
    assert!(keys.contains(&"PROJ-790"), "expected PROJ-790 in {keys:?}");
    for r in &refs {
        assert_eq!(
            r.source,
            TicketSource::SmartCommit,
            "source should be SmartCommit"
        );
    }
}

#[test]
fn linker_commit_plain_mention() {
    let re = default_ticket_regex();
    let refs = extract_tickets_from_commit_msg("update PROJ-100 deps", &re);
    let keys: Vec<_> = refs.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, vec!["PROJ-100"]);
    assert_eq!(refs[0].source, TicketSource::SmartCommit);
}

#[test]
fn linker_commit_no_tickets() {
    let re = default_ticket_regex();
    let refs = extract_tickets_from_commit_msg("no tickets here", &re);
    assert!(refs.is_empty());
}

#[test]
fn linker_link_pr_dedupes_branch_and_commit() {
    let re = default_ticket_regex();
    let branch = "feat/PROJ-123-add-login";
    let commit_messages = vec![
        "Fix #PROJ-123 login bug".to_string(),
        "Add PROJ-456 feature".to_string(),
    ];
    let links = link_pr_to_tickets(branch, &commit_messages, &re);

    let proj123_count = links.iter().filter(|l| l.ticket_key == "PROJ-123").count();
    assert_eq!(
        proj123_count, 1,
        "PROJ-123 should appear exactly once (deduped)"
    );

    let keys: Vec<_> = links.iter().map(|l| l.ticket_key.as_str()).collect();
    assert!(keys.contains(&"PROJ-456"), "PROJ-456 should be included");

    let proj123_link = links.iter().find(|l| l.ticket_key == "PROJ-123").unwrap();
    assert_eq!(
        proj123_link.source,
        TicketSource::BranchName,
        "branch-sourced ticket should win dedup"
    );
    assert_eq!(proj123_link.confidence, 1.0);
}
