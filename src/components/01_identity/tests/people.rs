//! `PeopleDirectory` (AZ-4669, AZ-4682): users find each other by name, and learn an id and a name; of people with one
//! name also when each account was made.

use crate::support;

use contracts::{PeopleDirectory, Person};
use sc_clock::Timestamp;
use sqlx::PgConnection;
use support::START;
use support::accounts::{accounts, fixture};
use uuid::Uuid;

async fn named(conn: &mut PgConnection, name: &str, state: &str) -> Uuid {
    joined(conn, name, state, START).await
}

async fn joined(conn: &mut PgConnection, name: &str, state: &str, at: Timestamp) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO accounts (id, state, created_at, display_name, role) \
         VALUES ($1, $2, 'epoch'::timestamptz + $3::bigint * interval '1 microsecond', $4, 'user')",
    )
    .bind(id)
    .bind(state)
    .bind(at.as_unix_micros())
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
            active: true,
            joined_at: None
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
            active: false,
            joined_at: None
        }]
    );
    drop(people);
    f.finish().await;
}

#[tokio::test]
async fn people_with_one_name_in_any_case_come_with_the_time_their_account_was_made() {
    // Arrange
    let mut f = fixture().await;
    let caller = named(&mut f.conn, "Caller", "active").await;
    let later = Timestamp::from_unix_micros(START.as_unix_micros() + 86_400_000_001);
    let first = joined(&mut f.conn, "Ольга Коваль", "active", START).await;
    let second = joined(&mut f.conn, "ольга коваль", "active", later).await;
    let disabled = joined(&mut f.conn, "Ada", "disabled", START).await;
    let ada = joined(&mut f.conn, "Ada", "active", later).await;
    let alone = joined(&mut f.conn, "Ольга", "active", later).await;
    let people = accounts(&f.harness);

    // Act
    let mut found = people.find(caller, "").await.expect("find");
    let mut described = people
        .describe(caller, &[first, second, disabled, ada, alone])
        .await
        .expect("describe");

    // Assert
    let times = |people: &mut Vec<Person>| {
        people.sort_by_key(|person| person.id);
        people
            .iter()
            .map(|person| (person.id, person.joined_at))
            .collect::<Vec<_>>()
    };
    let expected = |mut of: Vec<(Uuid, Option<Timestamp>)>| {
        of.sort_by_key(|(id, _)| *id);
        of
    };
    let active = vec![
        (first, Some(START)),
        (second, Some(later)),
        (ada, Some(later)),
        (alone, None),
    ];
    let mut all = active.clone();
    all.push((disabled, Some(START)));
    assert_eq!(times(&mut found), expected(active));
    assert_eq!(times(&mut described), expected(all));
    drop(people);
    f.finish().await;
}
