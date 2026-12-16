//! One judgment identity and label mapping, with context-specific contrast palettes.
use super::theme::Theme;
use egui_sdl3::egui::Color32;
use quatrill_core::judgment::Judgment;

pub const HEADS: [Judgment; 6] = [
    Judgment::W1,
    Judgment::W2,
    Judgment::W3,
    Judgment::W4,
    Judgment::W5,
    Judgment::Miss,
];
pub const fn label(j: Judgment) -> &'static str {
    match j {
        Judgment::W1 => "Marvelous",
        Judgment::W2 => "Perfect",
        Judgment::W3 => "Great",
        Judgment::W4 => "Good",
        Judgment::W5 => "Boo",
        Judgment::Miss => "Miss",
        Judgment::Held => "Held",
        Judgment::Dropped => "Dropped",
        Judgment::MineHit => "Mine",
        Judgment::MineAvoided => "",
    }
}
pub const HEAD_LABELS: [&str; 6] = [
    label(HEADS[0]),
    label(HEADS[1]),
    label(HEADS[2]),
    label(HEADS[3]),
    label(HEADS[4]),
    label(HEADS[5]),
];
const DARK: [[u8; 3]; 6] = [
    [146, 224, 242],
    [241, 219, 148],
    [159, 216, 158],
    [180, 175, 232],
    [239, 179, 130],
    [242, 129, 129],
];
const LIGHT: [[u8; 3]; 6] = [
    [49, 123, 145],
    [151, 115, 29],
    [60, 119, 64],
    [106, 90, 166],
    [171, 91, 41],
    [174, 63, 63],
];
fn color([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub fn hud(j: Judgment) -> (&'static str, Color32) {
    let rgb = match j {
        Judgment::W1 => DARK[0],
        Judgment::W2 => DARK[1],
        Judgment::W3 | Judgment::Held => DARK[2],
        Judgment::W4 => DARK[3],
        Judgment::W5 => DARK[4],
        Judgment::Miss | Judgment::Dropped | Judgment::MineHit => DARK[5],
        Judgment::MineAvoided => [220, 230, 235],
    };
    (label(j), color(rgb))
}
pub fn profile_colors(t: &Theme) -> [Color32; 6] {
    (if t.dark { DARK } else { LIGHT }).map(color)
}
pub fn results_colors(t: &Theme) -> [Color32; 6] {
    [
        t.accent, t.success, t.success, t.warning, t.warning, t.danger,
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn head_order_and_names_match_hud_and_results() {
        assert_eq!(
            HEAD_LABELS,
            ["Marvelous", "Perfect", "Great", "Good", "Boo", "Miss"]
        );
        for t in super::super::theme::builtins() {
            for (i, j) in HEADS.into_iter().enumerate() {
                assert_eq!(hud(j).0, HEAD_LABELS[i]);
                if t.dark {
                    assert_eq!(hud(j).1, profile_colors(&t)[i]);
                }
            }
        }
        assert_eq!(hud(Judgment::MineAvoided).0, "");
    }
}
