//! Who may administer data servers: the rule of 07's admin services. A signed-in admin passes only with a session
//! principal of role admin (a device token never does, whatever its account's role); the operator is the trusted
//! command line.

use contracts::{Actor, PrincipalKind, Role};
use uuid::Uuid;

pub(crate) fn may_administer(actor: &Actor) -> bool {
    match actor {
        Actor::Operator => true,
        Actor::Admin(principal) => {
            principal.kind == PrincipalKind::Session && principal.role == Role::Admin
        }
    }
}

/// The audit actor: the admin's account and session ids, none for the operator.
pub(crate) fn audit_actor(actor: &Actor) -> (Option<Uuid>, Option<Uuid>) {
    match actor {
        Actor::Admin(principal) => (
            Some(principal.account_id),
            Some(principal.session_or_device_id),
        ),
        Actor::Operator => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use contracts::Principal;

    use super::*;

    fn admin(kind: PrincipalKind, role: Role) -> Actor {
        Actor::Admin(Principal {
            account_id: Uuid::nil(),
            kind,
            session_or_device_id: Uuid::nil(),
            role,
            label: String::new(),
        })
    }

    #[test]
    fn only_an_admin_session_or_the_operator_may_administer() {
        // Arrange
        let cases = [
            (admin(PrincipalKind::Session, Role::Admin), true),
            (admin(PrincipalKind::Session, Role::User), false),
            (admin(PrincipalKind::Device, Role::Admin), false),
            (admin(PrincipalKind::Device, Role::User), false),
            (Actor::Operator, true),
        ];

        for (actor, expected) in cases {
            // Act
            let permitted = may_administer(&actor);

            // Assert
            assert_eq!(permitted, expected, "{actor:?}");
        }
    }
}
