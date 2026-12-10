/// Replaces `{0}`, `{1}`... in `template` with `values`.
pub fn fill(template: &str, values: &[&str]) -> String {
    let mut text = template.to_string();
    for (index, value) in values.iter().enumerate() {
        text = text.replace(&format!("{{{index}}}"), value);
    }
    text
}
