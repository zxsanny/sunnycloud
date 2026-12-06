//! A server whose composition wired no data server (AZ-4521 fills the ports): every data server route, the join
//! exchange and the admin routes refuse every caller with the same 403 and call nothing.

use serde_json::json;

use super::support::Stack;
use crate::auth::support::ADMIN_TOKEN;
use crate::harness::data_servers::DATA_SERVER_TOKEN;

#[tokio::test]
async fn without_data_server_ports_every_route_of_the_family_refuses_everyone_alike() {
    // Arrange
    let stack = Stack::start_unwired().await;
    let exchange = json!({"join_code": "sc_dsj_x", "public_key": "AA=="}).to_string();

    // Act
    let join = stack
        .call(
            "POST",
            "/api/v1/data-server-enrolments",
            &[],
            exchange.as_bytes(),
        )
        .await;
    let data_server = stack
        .as_data_server("GET", "/api/v1/data-server/wanted-blobs", &[], b"")
        .await;
    let anonymous = stack
        .call("GET", "/api/v1/data-server/wanted-blobs", &[], b"")
        .await;
    let admin = stack
        .as_token(ADMIN_TOKEN, "GET", "/api/v1/admin/data-servers", &[], b"")
        .await;

    // Assert
    let first = join.problem();
    assert_eq!(first["code"], "forbidden");
    for reply in [&join, &data_server, &anonymous, &admin] {
        assert_eq!(reply.status, 403);
        assert_eq!(reply.problem(), first);
    }
    assert!(stack.ports_untouched());
    assert!(
        stack.data_server_auth.calls().is_empty(),
        "no authenticator is wired"
    );
    assert_ne!(DATA_SERVER_TOKEN, "", "the token was presented");
    stack.stop().await;
}
