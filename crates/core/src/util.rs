/// Compares `actual` with the golden file at `path` (relative to the package root).
/// Writes the file only when `UPDATE_GOLDEN=1`; otherwise a mismatch fails the test
/// and leaves the tree untouched.
#[cfg(test)]
pub(crate) fn assert_golden(path: &str, actual: &str) {
    if std::env::var("UPDATE_GOLDEN").as_deref() == Ok("1") {
        std::fs::write(path, actual).unwrap_or_else(|e| panic!("cannot write golden {path}: {e}"));
        return;
    }
    let expected = std::fs::read_to_string(path).unwrap_or_else(|e| {
        panic!("cannot read golden {path}: {e}; create it with UPDATE_GOLDEN=1")
    });
    assert!(
        expected == actual,
        "golden file {path} is out of date; run the test with UPDATE_GOLDEN=1 to regenerate it"
    );
}
