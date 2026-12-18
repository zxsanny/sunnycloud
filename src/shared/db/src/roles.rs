//! Role verification at `Db::connect` (ADR-014).

use sqlx::{PgConnection, PgPool};

use crate::config::DbRole;
use crate::error::DbError;

/// The connected user is the requested role and, for the API role, can neither bypass nor alter what
/// row-level security protects.
pub(crate) async fn verify(pool: &PgPool, role: DbRole) -> Result<(), DbError> {
    let mut conn = pool.acquire().await?;
    match problem(&mut conn, role).await? {
        Some(problem) => Err(DbError::WrongRole(problem)),
        None => Ok(()),
    }
}

/// Why the connected user may not serve as `role`, if it may not: the wrong user, or for the API role a
/// privilege that defeats row-level security.
pub(crate) async fn problem(
    conn: &mut PgConnection,
    role: DbRole,
) -> Result<Option<&'static str>, DbError> {
    let user: String = sqlx::query_scalar("SELECT current_user::text")
        .fetch_one(&mut *conn)
        .await?;
    if user != role.user() {
        return Ok(Some("the connected user is not the requested role"));
    }
    if role == DbRole::Api {
        return api_privilege_problem(conn).await;
    }
    Ok(None)
}

/// Why the current user may not serve as the API role, if it may not. The application schema is `public`
/// (`deploy/postgres/initdb.d/10-roles.sh`); a member of its owner role counts as the owner. The API role may only
/// execute the replication admin's functions (ADR-019 row 014, AZ-4518): CREATEROLE, REPLICATION or a membership in
/// `sunnycloud_replication_admin` would let it make replication logins and slots of its own.
pub(crate) async fn api_privilege_problem(
    conn: &mut PgConnection,
) -> Result<Option<&'static str>, DbError> {
    let (superuser, bypass_rls, owns_schema, create_role, replication, replication_admin): (
        bool,
        bool,
        bool,
        bool,
        bool,
        bool,
    ) = sqlx::query_as(
        "SELECT r.rolsuper, r.rolbypassrls, pg_has_role(r.oid, n.nspowner, 'MEMBER'), r.rolcreaterole, \
         r.rolreplication, EXISTS (SELECT FROM pg_roles a WHERE a.rolname = 'sunnycloud_replication_admin' \
         AND pg_has_role(r.oid, a.oid, 'MEMBER')) \
         FROM pg_roles r, pg_namespace n \
         WHERE r.rolname = current_user AND n.nspname = 'public'",
    )
    .fetch_one(conn)
    .await?;
    Ok(if superuser {
        Some("the API role is a superuser")
    } else if bypass_rls {
        Some("the API role has BYPASSRLS")
    } else if owns_schema {
        Some("the API role owns the application schema")
    } else if create_role {
        Some("the API role has CREATEROLE")
    } else if replication {
        Some("the API role has REPLICATION")
    } else if replication_admin {
        Some("the API role is a member of the replication admin role")
    } else {
        None
    })
}
