//! Rust port of selected Wagtail Python modules.

pub mod harness;
pub mod image_operations;
pub mod py;
mod py_unicode_tables;
pub mod rect;

#[cfg(test)]
mod tests {
    const IMAGE_OPERATIONS_REFERENCE: &str = include_str!("../../reference/image_operations.json");

    #[test]
    fn reference_outputs_are_present() {
        assert!(IMAGE_OPERATIONS_REFERENCE
            .contains("\"source\": \"wagtail/images/image_operations.py\""));
    }
}
