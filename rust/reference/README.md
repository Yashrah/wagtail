# Reference outputs

Source: https://github.com/Yashrah/wagtail @ 87cb0baa5a3305c18046a4c92c75f18f91b3f139

`image_operations.json` records what `wagtail/images/image_operations.py` returns
and raises at that revision. Inputs come from the existing tests
(`wagtail/images/tests/test_image_operations.py` and `test_transform.py`), plus
the filter specs and `_check_size` inputs those tests exercise.

Values carry their Python type (`int` or `float`, with `repr` for floats), and
errors carry the exception type and message. `matches_test` is true when the
output equals what the Python test asserts.

Regenerate from the workspace root, with Django installed:

    python rust/reference/capture_image_operations.py repo > rust/reference/image_operations.json

## FillOperation parity tools

`fill_operation_oracle.py` is the Python side of the `fill_operation` binary
(`rust/ported/src/bin/fill_operation.rs`). Both read the same
`{"args": [...], "kwargs": {...}}` lines and print `{"result": ...}` or
`{"error": {...}}`, so their outputs can be diffed:

    python rust/reference/fill_operation_oracle.py repo run < in.jsonl
    cargo run --manifest-path rust/Cargo.toml --bin fill_operation -- run < in.jsonl

`gen_py_unicode_tables.py` regenerates `rust/ported/src/py_unicode_tables.rs`
(the whitespace, decimal digit and printable tables `int()` and `repr()` use).

Known limit: widths and heights outside the i64 range raise `PortLimitError`
in Rust, where Python accepts them.
