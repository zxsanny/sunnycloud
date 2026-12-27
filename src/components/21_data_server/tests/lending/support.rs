//! A main server's lending over a real database, with a manual clock and a settable database epoch.

use std::sync::Arc;

use contracts::{
    AccountLifecycleHook, Actor, JoinedStorageMachine, Principal, PrincipalKind, Role,
    StorageLending,
};
use sc_clock::ManualClock;
use sc_db::DbTx;
use sc_observability::{BuildInfo, Metrics};
use sc_testdb::clock_at_start;
use sunnycloud_data_server::{LendingMetrics, MainLending, MainMachineAuthenticator};
use uuid::Uuid;

use crate::lending::account_repo;
pub use crate::lending::kd::Env;

pub struct Lending {
    pub port: MainLending,
    pub auth: MainMachineAuthenticator,
    pub clock: Arc<ManualClock>,
    pub metrics: Arc<LendingMetrics>,
}

impl Lending {
    pub fn new(env: &Env) -> Lending {
        let clock = clock_at_start();
        let metrics = Metrics::new(BuildInfo {
            version: "test",
            commit: "test",
            test_clock: true,
        })
        .expect("metrics");
        let metrics = Arc::new(LendingMetrics::register(&metrics).expect("lending metrics"));
        Lending {
            port: MainLending::new(
                env.api.clone(),
                env.audit(),
                clock.clone(),
                env.epoch.clone(),
                metrics.clone(),
            ),
            auth: MainMachineAuthenticator::new(env.api.clone(), clock.clone(), env.epoch.clone()),
            clock,
            metrics,
        }
    }

    /// An active person as sign-in makes one: with an invite, or without (`signed_up`).
    pub async fn person(&self, env: &Env, signed_up: bool) -> Principal {
        let id = Uuid::new_v4();
        env.db
            .admin_exec(&format!(
                "INSERT INTO accounts (id, state, display_name, role, created_at) VALUES ('{id}', 'active', 'p', 'user', '2026-11-05T12:00:00Z')"
            ))
            .await;
        let hook = async |tx: &mut DbTx| {
            if signed_up {
                self.port.initialize_signed_up(tx, id).await
            } else {
                self.port.initialize(tx, id).await
            }
        };
        account_repo::in_system_scope(&env.api, hook)
            .await
            .expect("account hook");
        Principal {
            account_id: id,
            kind: PrincipalKind::Session,
            session_or_device_id: Uuid::new_v4(),
            role: Role::User,
            label: String::new(),
        }
    }

    pub async fn joined(&self, person: &Principal, name: &str) -> JoinedStorageMachine {
        let added = self.port.add(person, name).await.expect("add");
        self.port
            .join(added.join_code.expose())
            .await
            .expect("join")
    }
}

pub fn admin() -> Actor {
    Actor::Operator
}

pub async fn set_state(env: &Env, account: Uuid, state: &str) {
    env.db
        .admin_exec(&format!(
            "UPDATE accounts SET state = '{state}' WHERE id = '{account}'"
        ))
        .await;
}
