//! A listing the daemon gives page by page.

use ipc_schema::PageToken;

use super::{Answer, Ticket};
use crate::text::Shown;

#[derive(Debug)]
pub struct Paged<T> {
    pub items: Vec<T>,
    next: Option<PageToken>,
    pub loading: bool,
    pub error: Option<Shown>,
    ticket: Ticket,
    /// The next answer takes the place of what is there.
    fresh: bool,
}

impl<T> Default for Paged<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next: None,
            loading: false,
            error: None,
            ticket: 0,
            fresh: true,
        }
    }
}

impl<T> Paged<T> {
    /// Asks for the first page. What is there stays until it comes.
    pub fn reload(&mut self) -> (Ticket, Option<PageToken>) {
        self.fresh = true;
        self.ask(None)
    }

    /// Forgets everything, also what is still on its way.
    pub fn clear(&mut self) {
        *self = Self {
            ticket: self.ticket + 1,
            ..Self::default()
        };
    }

    /// Asks for the page after the last one, if there is one and nothing is on its way.
    pub fn more(&mut self) -> Option<(Ticket, Option<PageToken>)> {
        if self.loading {
            return None;
        }
        let next = self.next.clone()?;
        Some(self.ask(Some(next)))
    }

    pub fn has_more(&self) -> bool {
        self.next.is_some()
    }

    /// Takes a page in. Returns the next question when the page was empty although there are more.
    pub fn answer(
        &mut self,
        ticket: Ticket,
        page: Answer<(Vec<T>, Option<PageToken>)>,
    ) -> Option<(Ticket, Option<PageToken>)> {
        if ticket != self.ticket {
            return None;
        }
        self.loading = false;
        let (items, next) = match page {
            Ok(page) => page,
            Err(error) => {
                self.error = Some(Shown::from(&error));
                return None;
            }
        };
        if std::mem::take(&mut self.fresh) {
            self.items.clear();
        }
        // A page token that leads to itself would never end.
        let ends = next == self.next && next.is_some();
        self.next = next.filter(|_| !ends);
        let nothing_came = items.is_empty();
        self.items.extend(items);
        if nothing_came { self.more() } else { None }
    }

    fn ask(&mut self, page: Option<PageToken>) -> (Ticket, Option<PageToken>) {
        self.ticket += 1;
        self.loading = true;
        self.error = None;
        (self.ticket, page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon_client::ClientError;

    fn token(text: &str) -> Option<PageToken> {
        Some(PageToken(text.to_owned()))
    }

    #[test]
    fn pages_are_put_one_after_the_other_until_there_are_no_more() {
        // Arrange
        let mut list = Paged::default();

        // Act
        let (first, page) = list.reload();
        assert_eq!(page, None);
        assert_eq!(list.answer(first, Ok((vec![1, 2], token("2")))), None);
        let (second, page) = list.more().expect("a second page");
        assert_eq!(page, token("2"));
        assert_eq!(list.more(), None, "one question at a time");
        assert_eq!(list.answer(second, Ok((vec![3], None))), None);

        // Assert
        assert_eq!(list.items, [1, 2, 3]);
        assert!(!list.has_more());
        assert_eq!(list.more(), None);
    }

    #[test]
    fn an_empty_page_with_a_next_one_is_passed_over() {
        // Arrange
        let mut list: Paged<i32> = Paged::default();
        let (first, _) = list.reload();

        // Act
        let next = list.answer(first, Ok((vec![], token("2"))));

        // Assert
        let (second, page) = next.expect("the next question");
        assert_eq!(page, token("2"));
        list.answer(second, Ok((vec![7], None)));
        assert_eq!(list.items, [7]);
    }

    #[test]
    fn empty_pages_that_lead_to_themselves_end() {
        // Arrange
        let mut list: Paged<i32> = Paged::default();
        let (first, _) = list.reload();
        let (second, _) = list
            .answer(first, Ok((vec![], token("2"))))
            .expect("a question");

        // Act
        let next = list.answer(second, Ok((vec![], token("2"))));

        // Assert
        assert_eq!(next, None);
        assert!(!list.has_more());
    }

    #[test]
    fn an_answer_to_an_older_question_is_dropped() {
        // Arrange
        let mut list = Paged::default();
        let (old, _) = list.reload();
        let (new, _) = list.reload();

        // Act
        list.answer(new, Ok((vec!["new"], None)));
        list.answer(old, Ok((vec!["old"], None)));

        // Assert
        assert_eq!(list.items, ["new"]);
    }

    #[test]
    fn a_failed_page_keeps_what_is_there_and_can_be_asked_again() {
        // Arrange
        let mut list = Paged::default();
        let (first, _) = list.reload();
        list.answer(first, Ok((vec![1], token("2"))));
        let (second, _) = list.more().expect("a second page");

        // Act
        list.answer(second, Err(ClientError::Timeout));

        // Assert
        assert_eq!(list.items, [1]);
        assert!(list.error.is_some());
        assert_eq!(list.more().expect("again").1, token("2"));
    }
}
