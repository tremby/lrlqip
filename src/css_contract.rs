//! The encoder and `lqip-decoder.css` must agree on the bit layout.
//! This parses the stylesheet and checks every shift, modulus, offset and base-colour formula
//! against the constants the encoder packs with.

use lrlqip::layout::*;

const CSS: &str = include_str!("../lqip-decoder.css");

/// Value of custom property `name`, e.g. "--lqip-ca", up to the closing ';'.
fn property(name: &str) -> &'static str {
    let key = format!("{name}: ");
    let start = CSS.find(&key).unwrap_or_else(|| panic!("{name} missing from lqip-decoder.css")) + key.len();
    let end = start + CSS[start..].find(';').unwrap();
    CSS[start..end].trim()
}

/// Parse `mod(round(down, calc((var(--lqip) + OFFSET) / DIV)), MOD)`.
fn parse_field(name: &str) -> (i32, u32, u32) {
    let v = property(name);
    let inner = v.strip_prefix("mod(round(down, calc((var(--lqip) + ")
        .unwrap_or_else(|| panic!("unexpected shape for {name}: {v}"));
    let (offset, rest) = inner.split_once(") / ").unwrap();
    let (div, rest) = rest.split_once(")), ").unwrap();
    let modulus = rest.strip_suffix(')').unwrap();
    (offset.parse().unwrap(), div.parse().unwrap(), modulus.parse().unwrap())
}

#[test]
fn cells_match_layout() {
    for (name, shift) in ["ca", "cb", "cc", "cd", "ce", "cf"].iter().zip(CELL_SHIFTS) {
        let (offset, div, modulus) = parse_field(&format!("--lqip-{name}"));
        assert_eq!(offset, OFFSET, "{name}: offset");
        assert_eq!(div, 1 << shift, "{name}: divisor");
        assert_eq!(modulus, 4, "{name}: 2-bit field");
    }
}

#[test]
fn base_colour_fields_match_layout() {
    let (offset, div, modulus) = parse_field("--lqip-ll");
    assert_eq!((offset, div, modulus), (OFFSET, 1 << LL_SHIFT, 4));
    let (offset, div, modulus) = parse_field("--lqip-aaa");
    assert_eq!((offset, div, modulus), (OFFSET, 1 << AAA_SHIFT, 8));
    // bbb has no division: the low 3 bits.
    assert_eq!(property("--lqip-bbb"), format!("mod(calc(var(--lqip) + {OFFSET}), 8)"));
}

#[test]
fn base_colour_formula_matches_encoder() {
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let css = squash(CSS);
    for expected in [
        format!("calc(var(--lqip-ll) / 3 * {L_SCALE} + {L_OFFSET})"),
        format!("calc(var(--lqip-aaa) / 8 * {AB_SCALE} - {AB_OFFSET})"),
        // note the +1 on b: decoder and encoder must both have it
        format!("calc((var(--lqip-bbb) + 1) / 8 * {AB_SCALE} - {AB_OFFSET})"),
    ] {
        assert!(css.contains(&expected), "lqip-decoder.css lacks `{expected}`");
    }
}

#[test]
fn cell_positions_are_row_major() {
    // ca..cc are the top row (y = 25%) left to right; cd..cf the bottom row (75%).
    // Each cell has gradients at its centre; check the x/y centres per cell.
    let at = |name: &str| -> String {
        let key = format!("var(--lqip-{name}-clr),\n");
        let i = CSS.find(&key).unwrap_or_else(|| panic!("no plain gradient for {name}"));
        let head = &CSS[..i];
        let line = head.lines().rev().find(|l| l.contains(" at ")).unwrap();
        line.split(" at ").nth(1).unwrap().trim_end_matches(',').to_string()
    };
    assert_eq!(at("ca"), "16.67% 25%");
    assert_eq!(at("cb"), "50% 25%");
    assert_eq!(at("cc"), "83.33% 25%");
    assert_eq!(at("cd"), "16.67% 75%");
    assert_eq!(at("ce"), "50% 75%");
    assert_eq!(at("cf"), "83.33% 75%");
}
