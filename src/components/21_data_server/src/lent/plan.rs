//! Which lent computers get a copy of a file (D66): two, of two different people, those with the most room first; one
//! while only one person lends.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

/// Copies wanted of every file, each with another person.
const WANTED: usize = 2;

/// A computer that can be counted on: joined, its owner active, and heard from lately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Lender {
    pub owner: Uuid,
    pub room: u64,
}

/// Picks computers for one file of `len` stored bytes and takes the room from them. `present` are all computers with a
/// row for the file, `kept` those of them whose copy is not being erased.
pub(super) fn choose(
    lenders: &mut HashMap<Uuid, Lender>,
    present: &[Uuid],
    kept: &[Uuid],
    len: u64,
) -> Vec<Uuid> {
    let mut owners: HashSet<Uuid> = kept
        .iter()
        .filter_map(|machine| lenders.get(machine))
        .map(|lender| lender.owner)
        .collect();
    let mut chosen = Vec::new();
    while owners.len() < WANTED {
        let best = lenders
            .iter_mut()
            .filter(|(id, lender)| {
                lender.room >= len && !owners.contains(&lender.owner) && !present.contains(id)
            })
            .max_by_key(|(id, lender)| (lender.room, **id));
        let Some((id, lender)) = best else {
            break;
        };
        lender.room -= len;
        owners.insert(lender.owner);
        chosen.push(*id);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn lenders(all: &[(u128, u128, u64)]) -> HashMap<Uuid, Lender> {
        all.iter()
            .map(|(machine, owner, room)| {
                let lender = Lender {
                    owner: id(*owner),
                    room: *room,
                };
                (id(*machine), lender)
            })
            .collect()
    }

    #[test]
    fn two_people_get_a_copy_each_and_the_roomiest_computer_of_each_is_used() {
        // Arrange
        let mut all = lenders(&[(1, 10, 50), (2, 10, 90), (3, 20, 40), (4, 30, 20)]);

        // Act
        let chosen = choose(&mut all, &[], &[], 30);

        // Assert
        assert_eq!(chosen, vec![id(2), id(3)]);
        assert_eq!((all[&id(2)].room, all[&id(3)].room), (60, 10));
    }

    #[test]
    fn one_person_with_two_computers_holds_one_copy() {
        // Arrange
        let mut all = lenders(&[(1, 10, 50), (2, 10, 90)]);

        // Act
        let first = choose(&mut all, &[], &[], 30);
        let again = choose(&mut all, &first, &first, 30);

        // Assert
        assert_eq!(first, vec![id(2)]);
        assert!(again.is_empty());
    }

    #[test]
    fn a_copy_on_a_computer_that_stopped_answering_is_replaced_and_full_ones_are_passed_over() {
        // Arrange
        let silent = id(9);
        let mut all = lenders(&[(1, 10, 50), (2, 20, 5), (3, 30, 40)]);

        // Act
        let chosen = choose(&mut all, &[silent, id(1)], &[silent, id(1)], 30);

        // Assert
        assert_eq!(chosen, vec![id(3)]);
    }

    #[test]
    fn a_computer_still_erasing_the_file_is_not_chosen_for_it() {
        // Arrange
        let mut all = lenders(&[(1, 10, 50), (2, 20, 50)]);

        // Act
        let chosen = choose(&mut all, &[id(1)], &[], 30);

        // Assert
        assert_eq!(chosen, vec![id(2)]);
    }
}
