= Code Blocks and Raw Content

Inline `let x = 1` code mixes with regular text in this paragraph.

A short raw block with no language tag (no syntax highlighting):

```
plain raw content
preserves    indentation
and  multiple   spaces
```

A Rust code block with syntax highlighting:

```rust
fn fibonacci(n: u32) -> u64 {
    match n {
        0 => 0,
        1 => 1,
        _ => fibonacci(n - 1) + fibonacci(n - 2),
    }
}
```

A Python code block with different keywords:

```python
def fibonacci(n: int) -> int:
    if n < 2:
        return n
    a, b = 0, 1
    for _ in range(n - 1):
        a, b = b, a + b
    return b
```

A long single-line raw block to exercise horizontal-overflow handling:

```
this_is_a_long_line_of_code_that_might_overflow_the_horizontal_extent_of_the_slide_body()
```
