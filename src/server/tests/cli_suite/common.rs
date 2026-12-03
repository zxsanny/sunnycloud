//! Helpers of more than one case module: a command line as words.

pub fn words(line: &str) -> Vec<&str> {
    line.split_whitespace().collect()
}
