# Code Documentation Rules

Follow these rules for every function or method written or modified in this repository.

## Rules

1. **Scope**: Apply to application/production code only. Do not document or alter `#[cfg(test)]` modules or test-only functions.
2. **Language**: Write all comments (`///` and `//`) in English.
3. **Function header (`///`)**: Immediately before every function or method declaration (and above attributes like `#[allow(...)]` or `#[inline]`):
   - Start with one simple sentence describing what the function does (including receiver behavior for `self`, `&self`, or `&mut self`).
   - Follow with one bullet line per explicit non-`self` parameter: ``/// - `param`: short simple description.`` (include unused parameters like `_theme`).
   - Wrap identifiers, expressions, types, URLs, and bracketed syntax (for example `` `Option<T>` ``, `` `[u8; 3]` ``, `` `0..1` ``) in backticks to avoid `rustdoc` warnings.
4. **Conditions and choices (`//`)**: Inside function bodies:
   - Place a concise `//` comment directly above conditions and branches (`if`, `else if`, `else`, `if let`, `let ... else`, `match` arms, early returns / guard clauses, and non-trivial `while` or filter checks).
   - Explain algorithmic, heuristic, or design choices (thresholds, clamping, ordering, fallbacks, sampling, layout decisions) with `// Choice: ...`.
5. **No unintended code changes**: When documenting existing code, only add or refine `///` and `//` comments without changing executable logic, signatures, or attributes.

## Example

```rust
/// Extracts up to `count` visually distinct dominant colors from an image.
/// - `pixbuf`: source image whose pixels are sampled.
/// - `count`: maximum number of dominant colors to return.
pub fn extract_dominant_colors(pixbuf: &Pixbuf, count: usize) -> Vec<Color> {
    // Return immediately when no colors are requested.
    if count == 0 {
        return Vec::new();
    }
    // Choice: sample roughly a 48x48 grid to stay fast on large images.
    let step_x = (width / 48).max(1);
    let step_y = (height / 48).max(1);
    // ...
}
```
