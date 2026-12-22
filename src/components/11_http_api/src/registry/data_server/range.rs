//! The `Range` header of the stored bytes route. A data server asks for one closed range `bytes=<start>-<end>`;
//! the port carries no total size, so an open-ended, suffix or multiple range cannot be answered with a correct
//! `Content-Range` and is refused with 416 like any range this route does not serve.

use axum::http::{HeaderMap, header};
use contracts::ByteRange;

/// `Ok(None)`: no `Range` header, the whole file. `Err(())`: a header this route does not serve.
pub(in crate::registry) fn requested(headers: &HeaderMap) -> Result<Option<ByteRange>, ()> {
    let mut values = headers.get_all(header::RANGE).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(());
    }
    let text = value.to_str().map_err(|_| ())?;
    let (unit, spec) = text.split_once('=').ok_or(())?;
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return Err(());
    }
    let (start, end) = spec.trim().split_once('-').ok_or(())?;
    let start: u64 = start.parse().map_err(|_| ())?;
    let end: u64 = end.parse().map_err(|_| ())?;
    if start > end {
        return Err(());
    }
    Ok(Some(ByteRange { start, end }))
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append(
                header::RANGE,
                HeaderValue::from_str(value).expect("a header value"),
            );
        }
        headers
    }

    #[test]
    fn no_range_header_asks_for_the_whole_file() {
        // Arrange
        let none = HeaderMap::new();

        // Act
        let range = requested(&none);

        // Assert
        assert_eq!(range, Ok(None));
    }

    #[test]
    fn one_closed_byte_range_is_read_with_both_ends_inclusive() {
        // Arrange
        let cases = ["bytes=0-0", "bytes=100-4199", " Bytes = 5-9 "];

        // Act
        let ranges: Vec<_> = cases
            .iter()
            .map(|case| requested(&headers(&[case])))
            .collect();

        // Assert
        assert_eq!(
            ranges,
            vec![
                Ok(Some(ByteRange { start: 0, end: 0 })),
                Ok(Some(ByteRange {
                    start: 100,
                    end: 4199
                })),
                Ok(Some(ByteRange { start: 5, end: 9 })),
            ]
        );
    }

    #[test]
    fn a_range_this_route_does_not_serve_is_refused() {
        // Arrange
        let cases = [
            "bytes=5-",
            "bytes=-500",
            "bytes=0-1,5-9",
            "bytes=9-3",
            "items=5-9",
            "bytes=a-b",
            "bytes=0-99999999999999999999999",
            "garbage",
        ];

        // Act
        let refused: Vec<bool> = cases
            .iter()
            .map(|case| requested(&headers(&[case])).is_err())
            .collect();

        // Assert
        assert_eq!(refused, vec![true; cases.len()]);
        assert!(requested(&headers(&["bytes=0-1", "bytes=2-3"])).is_err());
    }
}
