use pmflow_domain::*;

#[test]
fn sprint_future_to_active_ok() {
    let result = SprintState::Future.transition_to(SprintState::Active);
    assert_eq!(result.unwrap(), SprintState::Active);
}

#[test]
fn sprint_active_to_closed_ok() {
    let result = SprintState::Active.transition_to(SprintState::Closed);
    assert_eq!(result.unwrap(), SprintState::Closed);
}

#[test]
fn sprint_future_to_closed_invalid() {
    let err = SprintState::Future
        .transition_to(SprintState::Closed)
        .unwrap_err();
    assert!(matches!(err, DomainError::InvalidSprintTransition { .. }));
}

#[test]
fn sprint_closed_to_active_invalid() {
    let err = SprintState::Closed
        .transition_to(SprintState::Active)
        .unwrap_err();
    assert!(matches!(err, DomainError::InvalidSprintTransition { .. }));
}

#[test]
fn sprint_active_to_future_invalid() {
    let err = SprintState::Active
        .transition_to(SprintState::Future)
        .unwrap_err();
    assert!(matches!(err, DomainError::InvalidSprintTransition { .. }));
}

#[test]
fn pr_open_to_merged_ok() {
    let result = PrState::Open.transition_to(PrState::Merged);
    assert_eq!(result.unwrap(), PrState::Merged);
}

#[test]
fn pr_open_to_declined_ok() {
    let result = PrState::Open.transition_to(PrState::Declined);
    assert_eq!(result.unwrap(), PrState::Declined);
}

#[test]
fn pr_merged_to_open_invalid() {
    let err = PrState::Merged.transition_to(PrState::Open).unwrap_err();
    assert!(matches!(err, DomainError::InvalidPrTransition { .. }));
}

#[test]
fn alert_active_to_snoozed_ok() {
    let result = AlertState::Active.transition_to(AlertState::Snoozed);
    assert_eq!(result.unwrap(), AlertState::Snoozed);
}

#[test]
fn alert_snoozed_to_active_ok() {
    let result = AlertState::Snoozed.transition_to(AlertState::Active);
    assert_eq!(result.unwrap(), AlertState::Active);
}

#[test]
fn alert_active_to_acked_ok() {
    let result = AlertState::Active.transition_to(AlertState::Acked);
    assert_eq!(result.unwrap(), AlertState::Acked);
}

#[test]
fn alert_acked_to_resolved_ok() {
    let result = AlertState::Acked.transition_to(AlertState::Resolved);
    assert_eq!(result.unwrap(), AlertState::Resolved);
}

#[test]
fn alert_resolved_to_active_invalid() {
    let err = AlertState::Resolved
        .transition_to(AlertState::Active)
        .unwrap_err();
    assert!(matches!(err, DomainError::InvalidAlertTransition { .. }));
}

#[test]
fn alert_snoozed_to_resolved_invalid() {
    let err = AlertState::Snoozed
        .transition_to(AlertState::Resolved)
        .unwrap_err();
    assert!(matches!(err, DomainError::InvalidAlertTransition { .. }));
}
