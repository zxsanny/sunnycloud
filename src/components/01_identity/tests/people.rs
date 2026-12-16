//! `PeopleDirectory` (AZ-4669): users find each other by name, and learn an id and a name only.

mod support;

use contracts::{PeopleDirectory, Person};
use sqlx::PgConnection;
use support::START;
use support::accounts::{accounts, fixture};
use uuid::Uuid;

async fn named(conn: &mut PgConnection, name: &str, state: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO accounts (id, state, created_at, display_name, role) \
         VALUES ($1, $2, 'epoch'::timestamptz + $3::bigint * interval '1 microsecond', $4, 'user')",
    )
    .bind(id)
    .bind(state)
    .bind(START.as_unix_micros())
    .bind(name)
    .execute(conn)
    .await
    .expect("insert account");
    id
}

fn names(people: &[Person]) -> Vec<&str> {
    people.iter().map(|person| person.name.as_str()).collect()
}

#[tokio::test]
async fn active_users_are_found_by_a_part_of_their_name_in_any_case_without_the_caller() {
    // Arrange
    let mut f = fixture().await;
    let caller = named(&mut f.conn, "Olena Koval", "active").await;
    let olha = named(&mut f.conn, "Ольга Коваль", "active").await;
    for (name, state) in [
        ("oleh 100%", "active"),
        ("Ada", "active"),
        ("Oleksa", "disabled"),
        ("Oles", "deleting"),
    ] {
        named(&mut f.conn, name, state).await;
    }
    let people = accounts(&f.harness);

    // Act
    let by_part = people.find(caller, " OLE ").await.expect("find");
    let cyrillic = people.find(caller, "КОВ").await.expect("find");
    let literal = people.find(caller, "%").await.expect("find");
    let everyone = people.find(caller, "").await.expect("find");
    let nobody = people.find(caller, "zoe").await.expect("find");

    // Assert
    assert_eq!(names(&by_part), ["oleh 100%"]);
    assert_eq!(
        cyrillic,
        [Person {
            id: olha,
            name: "Ольга Коваль".to_owned(),
            active: true
        }]
    );
    assert_eq!(names(&literal), ["oleh 100%"], "% is an ordinary character");
    assert_eq!(names(&everyone), ["Ada", "oleh 100%", "Ольга Коваль"]);
    assert!(nobody.is_empty());
    drop(people);
    f.finish().await;
}

#[tokio::test]
async fn at_most_twenty_are_found_and_ids_are_described_in_any_state() {
    // Arrange
    let mut f = fixture().await;
    let caller = named(&mut f.conn, "Caller", "active").await;
    for index in 0..21 {
        named(&mut f.conn, &format!("User {index:02}"), "active").await;
    }
    let disabled = named(&mut f.conn, "Gone", "disabled").await;
    let people = accounts(&f.harness);

    // Act
    let found = people.find(caller, "user").await.expect("find");
    let described = people
        .describe(caller, &[disabled, Uuid::new_v4()])
        .await
        .expect("describe");

    // Assert
    assert_eq!(found.len(), 20);
    assert_eq!(found[19].name, "User 19");
    assert_eq!(
        described,
        [Person {
            id: disabled,
            name: "Gone".to_owned(),
            active: false
        }]
    );
    drop(people);
    f.finish().await;
}
