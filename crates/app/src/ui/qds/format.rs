//! Display formatting for finite measurements; missing/invalid UI data is not zero.
pub fn measurement(v: Option<f64>, unit: &str) -> String {
    v.filter(|v| v.is_finite())
        .map_or("—".into(), |v| format!("{v:.2}{unit}"))
}
pub fn signed_ms(v: Option<f64>) -> String {
    v.filter(|v| v.is_finite())
        .map_or("—".into(), |v| format!("{v:+.2} ms"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_values_and_signed_offsets_keep_display_contract() {
        assert_eq!(measurement(None, "%"), "—");
        assert_eq!(measurement(Some(f64::NAN), "%"), "—");
        assert_eq!(measurement(Some(98.25), "%"), "98.25%");
        assert_eq!(signed_ms(Some(0.0)), "+0.00 ms");
        assert_eq!(signed_ms(Some(-2.5)), "-2.50 ms");
    }
}
