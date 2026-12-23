//! The ceiling of one read of Google's lists (contract `google_drive_import.md` rule 13), with no I/O: a listing and
//! a change list are held in memory until they are planned, so a read stops before it holds more than
//! [`MAX_ITEMS`], and when Google's pages lead nowhere.

/// The most items one read holds (the owner's decision D65): about 150 to 200 MB.
const MAX_ITEMS: usize = 500_000;
/// Ten times the full pages of [`MAX_ITEMS`]: Google may send pages that are short or empty.
const MAX_PAGES: usize = 5_000;

/// Why a read stops before its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Overrun {
    /// More items or pages than one read takes.
    TooLarge,
    /// The next page is the one just read: the list would never end.
    SamePage,
}

/// The items read so far, never more than the ceiling.
pub(super) struct Gathered<T> {
    items: Vec<T>,
    pages: usize,
    max_items: usize,
    max_pages: usize,
}

impl<T> Gathered<T> {
    pub(super) fn new() -> Self {
        Self::up_to(MAX_ITEMS, MAX_PAGES)
    }

    fn up_to(max_items: usize, max_pages: usize) -> Self {
        Gathered {
            items: Vec::new(),
            pages: 0,
            max_items,
            max_pages,
        }
    }

    /// Adds the page read with the token `asked` (none for the first); `next` is the token of the page after it.
    pub(super) fn add(
        &mut self,
        asked: Option<&str>,
        page: Vec<T>,
        next: Option<&str>,
    ) -> Result<(), Overrun> {
        if next.is_some() && next == asked {
            return Err(Overrun::SamePage);
        }
        self.pages += 1;
        let more_pages = next.is_some() && self.pages >= self.max_pages;
        if more_pages || page.len() > self.max_items - self.items.len() {
            return Err(Overrun::TooLarge);
        }
        self.items.extend(page);
        Ok(())
    }

    pub(super) fn into_items(self) -> Vec<T> {
        self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_as_long_as_the_ceiling_is_read_and_one_item_more_is_too_large_and_not_held() {
        // Arrange
        let mut whole = Gathered::up_to(4, 10);
        let mut over = Gathered::up_to(4, 10);

        // Act
        let first = whole.add(None, vec![1, 2], Some("2"));
        let last = whole.add(Some("2"), vec![3, 4], None);
        let before = over.add(None, vec![1, 2], Some("2"));
        let past = over.add(Some("2"), vec![3, 4, 5], None);

        // Assert
        assert_eq!((first, last), (Ok(()), Ok(())));
        assert_eq!(whole.into_items(), [1, 2, 3, 4]);
        assert_eq!((before, past), (Ok(()), Err(Overrun::TooLarge)));
        assert_eq!(over.into_items(), [1, 2]);
    }

    #[test]
    fn a_page_that_names_itself_as_the_next_ends_the_read() {
        // Arrange
        let mut read = Gathered::up_to(100, 10);

        // Act
        let first = read.add(None, vec![1], Some("a"));
        let again = read.add(Some("a"), vec![2], Some("a"));

        // Assert
        assert_eq!((first, again), (Ok(()), Err(Overrun::SamePage)));
    }

    #[test]
    fn empty_pages_without_an_end_stop_at_the_page_limit_and_the_last_page_may_be_the_limit() {
        // Arrange
        let mut endless = Gathered::<u8>::up_to(100, 3);
        let mut ending = Gathered::<u8>::up_to(100, 3);

        // Act
        let endless: Vec<_> = [
            (None, Some("a")),
            (Some("a"), Some("b")),
            (Some("b"), Some("a")),
        ]
        .into_iter()
        .map(|(asked, next)| endless.add(asked, Vec::new(), next))
        .collect();
        let ending: Vec<_> = [(None, Some("a")), (Some("a"), Some("b")), (Some("b"), None)]
            .into_iter()
            .map(|(asked, next)| ending.add(asked, Vec::new(), next))
            .collect();

        // Assert
        assert_eq!(endless, [Ok(()), Ok(()), Err(Overrun::TooLarge)]);
        assert_eq!(ending, [Ok(()), Ok(()), Ok(())]);
    }
}
