//! The options a user saved as default for a tool, and the rule that decides which of them are
//! still good.
//!
//! The window and the windowless mode (right-click menu) both build their options from here, so
//! a saved value means the same in both. A saved value is used only while it still fits the tool's
//! descriptor, which can change between versions. Options marked `per_file` belong to one file
//! and are never saved. The functions are pure: reading and writing the file is up to the caller.

use std::collections::BTreeMap;

use outmark_core::{OptionKind, OptionSpec, OptionValue};

/// The usual value of every option.
pub fn default_values(options: &[OptionSpec]) -> BTreeMap<String, OptionValue> {
    options.iter().map(|spec| (spec.key.clone(), usual(spec))).collect()
}

/// The usual value of one option.
fn usual(spec: &OptionSpec) -> OptionValue {
    match &spec.kind {
        OptionKind::Choice { default, .. } => OptionValue::Text(default.clone()),
        OptionKind::Number { default, .. } => OptionValue::Number(*default),
        OptionKind::Bool { default } => OptionValue::Bool(*default),
    }
}

/// Whether `value`, read from the file, is one the option can take.
pub fn fits(kind: &OptionKind, value: &OptionValue) -> bool {
    match (kind, value) {
        (OptionKind::Choice { choices, .. }, OptionValue::Text(text)) => {
            choices.iter().any(|choice| &choice.value == text)
        }
        (OptionKind::Number { min, max, step, zero_label, .. }, OptionValue::Number(n)) => {
            // inside min..max and on the step grid, or the "not set" zero
            n.is_finite() && normalize_number(*n, *min, *max, *step, zero_label.is_some()) == *n
        }
        (OptionKind::Bool { .. }, OptionValue::Bool(_)) => true,
        _ => false,
    }
}

/// Decimal places of a number as written, such as 1 for 0.1. Rust's `{}` never uses exponent
/// notation, so the digits after the point are all there is (`String(1e-7)` in JavaScript is
/// "1e-7": same count).
fn decimals_of(value: f64) -> usize {
    format!("{value}").split_once('.').map_or(0, |(_, fraction)| fraction.len())
}

/// Puts `value` inside min..max and on the grid of `step` that starts at min. Works with steps
/// such as 0.1 without floating point noise (0.30000000000000004). The value 0 is left alone when
/// the option has a zero label: it is the "not set" value, whatever min says.
///
/// Exact port of `normalizeNumber` in `src/shared/options.ts`. `Math.round` and `f64::round`
/// differ only on negative exact halves, and `(result - min) / step` is never negative after the
/// clamp. A NaN passes through, as in JavaScript (`f64::clamp` would panic or hide it).
pub fn normalize_number(value: f64, min: f64, max: f64, step: f64, has_zero_label: bool) -> f64 {
    if has_zero_label && value == 0.0 {
        return 0.0;
    }
    let raised = if value < min { min } else { value };
    let mut result = if raised > max { max } else { raised };
    if step > 0.0 {
        let decimals = decimals_of(step).max(decimals_of(min));
        // `toFixed(decimals)`, read back as a number
        let places = |n: f64| format!("{n:.decimals$}").parse::<f64>().unwrap_or(n);
        result = places(min + ((result - min) / step).round() * step);
        // rounding up may leave the range when max is not on the grid
        while result > max {
            result = places(result - step);
        }
        while result < min {
            result = places(result + step);
        }
    }
    result
}

/// The usual values of the tool, with the valid saved ones on top.
pub fn load_saved(
    options: &[OptionSpec],
    saved: &BTreeMap<String, OptionValue>,
) -> BTreeMap<String, OptionValue> {
    let mut values = default_values(options);
    for spec in options.iter().filter(|spec| !spec.per_file) {
        if let Some(value) = saved.get(&spec.key).filter(|value| fits(&spec.kind, value)) {
            values.insert(spec.key.clone(), value.clone());
        }
    }
    values
}

/// What to remember as the tool's default. `None` when every value that can be saved is the usual
/// one: what was saved is then forgotten, so that a later change of a usual value reaches the user.
/// Otherwise every option that can be saved with its value; one that is missing or does not fit
/// becomes the usual one.
pub fn values_to_save(
    options: &[OptionSpec],
    values: &BTreeMap<String, OptionValue>,
) -> Option<BTreeMap<String, OptionValue>> {
    let saved: BTreeMap<String, OptionValue> = options
        .iter()
        .filter(|spec| !spec.per_file)
        .map(|spec| {
            let value = match values.get(&spec.key) {
                Some(value) if fits(&spec.kind, value) => value.clone(),
                _ => usual(spec),
            };
            (spec.key.clone(), value)
        })
        .collect();
    let all_usual = options
        .iter()
        .filter(|spec| !spec.per_file)
        .all(|spec| values.get(&spec.key).is_none_or(|value| *value == usual(spec)));
    if all_usual { None } else { Some(saved) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use outmark_core::OptionChoice;

    fn spec(key: &str, kind: OptionKind, per_file: bool) -> OptionSpec {
        OptionSpec {
            key: key.into(),
            label: format!("option.{key}"),
            help: None,
            group: None,
            kind,
            per_file,
        }
    }

    fn choice(value: &str) -> OptionChoice {
        OptionChoice { value: value.into(), label: format!("choice.{value}"), help: None }
    }

    fn number(min: f64, max: f64, default: f64, step: f64, zero: Option<&str>) -> OptionKind {
        OptionKind::Number { min, max, default, step, zero_label: zero.map(Into::into) }
    }

    fn options() -> Vec<OptionSpec> {
        vec![
            spec(
                "mode",
                OptionKind::Choice { choices: vec![choice("auto"), choice("manual")], default: "auto".into() },
                false,
            ),
            spec("size", number(10.0, 20.0, 12.0, 1.0, None), false),
            spec("limit", number(5.0, 50.0, 0.0, 1.0, Some("option.none")), false),
            spec("images", OptionKind::Bool { default: true }, false),
            spec("firstPage", number(1.0, 999.0, 0.0, 1.0, Some("option.first")), true),
        ]
    }

    fn text(s: &str) -> OptionValue {
        OptionValue::Text(s.into())
    }

    fn map(pairs: &[(&str, OptionValue)]) -> BTreeMap<String, OptionValue> {
        pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
    }

    fn usual_map() -> BTreeMap<String, OptionValue> {
        map(&[
            ("mode", text("auto")),
            ("size", OptionValue::Number(12.0)),
            ("limit", OptionValue::Number(0.0)),
            ("images", OptionValue::Bool(true)),
            ("firstPage", OptionValue::Number(0.0)),
        ])
    }

    /// The usual values with `changes` on top.
    fn usual_with(changes: &[(&str, OptionValue)]) -> BTreeMap<String, OptionValue> {
        let mut values = usual_map();
        values.extend(map(changes));
        values
    }

    fn norm(value: f64, min: f64, max: f64, step: f64, zero: bool) -> f64 {
        normalize_number(value, min, max, step, zero)
    }

    #[test]
    fn default_values_takes_every_default() {
        assert_eq!(default_values(&options()), usual_map());
    }

    #[test]
    fn normalize_number_clamps_to_min_and_max() {
        assert_eq!(norm(0.0, 1.0, 10.0, 1.0, false), 1.0);
        assert_eq!(norm(500.0, 1.0, 10.0, 1.0, false), 10.0);
        assert_eq!(norm(7.0, 1.0, 10.0, 1.0, false), 7.0);
    }

    #[test]
    fn normalize_number_rounds_to_the_step_without_floating_point_noise() {
        assert_eq!(norm(0.3, 0.5, 5.0, 0.1, false), 0.5);
        assert_eq!(norm(1.26, 0.5, 5.0, 0.1, false), 1.3);
        assert_eq!(norm(0.1 + 0.2 + 0.5, 0.5, 5.0, 0.1, false), 0.8);
        assert_eq!(norm(4.96, 0.5, 5.0, 0.1, false), 5.0);
        assert_eq!(norm(2.6, 1.0, 100.0, 1.0, false), 3.0);
    }

    #[test]
    fn normalize_number_keeps_the_result_inside_the_range_when_max_is_off_the_grid() {
        assert_eq!(norm(10.0, 0.0, 10.0, 4.0, false), 8.0);
        assert_eq!(norm(9.0, 0.0, 10.0, 4.0, false), 8.0);
    }

    #[test]
    fn normalize_number_leaves_0_alone_when_there_is_a_zero_label() {
        assert_eq!(norm(0.0, 1.0, 999.0, 1.0, true), 0.0);
        assert_eq!(norm(-4.0, 1.0, 999.0, 1.0, true), 1.0);
        assert_eq!(norm(0.0, 1.0, 999.0, 1.0, false), 1.0);
    }

    #[test]
    fn normalize_number_lets_a_nan_through_like_javascript() {
        assert!(norm(f64::NAN, 1.0, 9.0, 1.0, false).is_nan());
    }

    #[test]
    fn fits_checks_the_type_and_the_limits() {
        let specs = options();
        let kind = |key: &str| &specs.iter().find(|s| s.key == key).unwrap().kind;
        assert!(fits(kind("mode"), &text("manual")));
        assert!(!fits(kind("mode"), &text("removed")));
        assert!(!fits(kind("mode"), &OptionValue::Number(1.0)));
        assert!(fits(kind("size"), &OptionValue::Number(15.0)));
        assert!(!fits(kind("size"), &OptionValue::Number(9.0)));
        assert!(!fits(kind("size"), &OptionValue::Number(14.5)));
        assert!(!fits(kind("size"), &OptionValue::Number(f64::INFINITY)));
        assert!(!fits(kind("size"), &OptionValue::Number(f64::NAN)));
        assert!(!fits(kind("size"), &text("15")));
        assert!(fits(kind("images"), &OptionValue::Bool(false)));
        assert!(!fits(kind("images"), &OptionValue::Number(0.0)));
    }

    #[test]
    fn load_saved_gives_the_usual_values_when_nothing_is_saved() {
        assert_eq!(load_saved(&options(), &BTreeMap::new()), usual_map());
    }

    #[test]
    fn load_saved_applies_the_valid_saved_values() {
        let saved = map(&[
            ("mode", text("manual")),
            ("size", OptionValue::Number(20.0)),
            ("limit", OptionValue::Number(5.0)),
            ("images", OptionValue::Bool(false)),
        ]);
        assert_eq!(load_saved(&options(), &saved), usual_with(&[
            ("mode", text("manual")),
            ("size", OptionValue::Number(20.0)),
            ("limit", OptionValue::Number(5.0)),
            ("images", OptionValue::Bool(false)),
        ]));
        let one = map(&[("size", OptionValue::Number(10.0))]);
        assert_eq!(load_saved(&options(), &one), usual_with(&[("size", OptionValue::Number(10.0))]));
    }

    #[test]
    fn load_saved_accepts_0_only_for_a_number_with_a_zero_label() {
        let saved = map(&[("limit", OptionValue::Number(0.0)), ("size", OptionValue::Number(0.0))]);
        let values = load_saved(&options(), &saved);
        assert_eq!(values["limit"], OptionValue::Number(0.0));
        assert_eq!(values["size"], OptionValue::Number(12.0));
    }

    #[test]
    fn load_saved_ignores_values_of_the_wrong_type() {
        let saved = map(&[
            ("mode", OptionValue::Number(1.0)),
            ("size", text("15")),
            ("limit", OptionValue::Bool(true)),
            ("images", text("false")),
        ]);
        assert_eq!(load_saved(&options(), &saved), usual_map());
    }

    #[test]
    fn load_saved_ignores_unknown_options_and_unknown_choices() {
        let saved = map(&[("gone", OptionValue::Number(3.0)), ("mode", text("removed"))]);
        assert_eq!(load_saved(&options(), &saved), usual_map());
    }

    #[test]
    fn load_saved_ignores_numbers_out_of_range_or_not_finite() {
        for (key, n) in [
            ("size", 9.0),
            ("limit", 51.0),
            ("size", 21.0),
            ("limit", 4.0),
            ("size", f64::INFINITY),
            ("size", f64::NAN),
            // between two steps
            ("size", 14.5),
        ] {
            let saved = map(&[(key, OptionValue::Number(n))]);
            assert_eq!(load_saved(&options(), &saved), usual_map(), "{key} {n}");
        }
    }

    #[test]
    fn load_saved_keeps_the_valid_values_next_to_the_invalid_ones() {
        let saved = map(&[("mode", text("removed")), ("size", OptionValue::Number(15.0))]);
        assert_eq!(load_saved(&options(), &saved), usual_with(&[("size", OptionValue::Number(15.0))]));
    }

    #[test]
    fn load_saved_ignores_a_saved_per_file_option() {
        let saved = map(&[("firstPage", OptionValue::Number(3.0))]);
        assert_eq!(load_saved(&options(), &saved), usual_map());
    }

    #[test]
    fn values_to_save_has_every_option_except_the_per_file_ones() {
        let values = usual_with(&[
            ("size", OptionValue::Number(15.0)),
            ("firstPage", OptionValue::Number(4.0)),
            ("gone", OptionValue::Number(1.0)),
        ]);
        assert_eq!(
            values_to_save(&options(), &values),
            Some(map(&[
                ("mode", text("auto")),
                ("size", OptionValue::Number(15.0)),
                ("limit", OptionValue::Number(0.0)),
                ("images", OptionValue::Bool(true)),
            ]))
        );
    }

    #[test]
    fn values_to_save_is_none_when_the_values_are_the_usual_ones() {
        assert_eq!(values_to_save(&options(), &usual_map()), None);
        assert_eq!(values_to_save(&options(), &usual_with(&[("firstPage", OptionValue::Number(4.0))])), None);
        // a missing value is the usual one
        assert_eq!(values_to_save(&options(), &BTreeMap::new()), None);
    }

    #[test]
    fn values_to_save_replaces_a_value_that_does_not_fit_by_the_usual_one() {
        let values = usual_with(&[("size", OptionValue::Number(99.0)), ("images", OptionValue::Bool(false))]);
        let saved = values_to_save(&options(), &values).unwrap();
        assert_eq!(saved["size"], OptionValue::Number(12.0));
        assert_eq!(saved["images"], OptionValue::Bool(false));
    }

    #[test]
    fn saved_options_come_back_on_load_without_the_per_file_ones() {
        let values = usual_with(&[
            ("mode", text("manual")),
            ("size", OptionValue::Number(18.0)),
            ("limit", OptionValue::Number(30.0)),
            ("images", OptionValue::Bool(false)),
            ("firstPage", OptionValue::Number(7.0)),
        ]);
        let saved = values_to_save(&options(), &values).unwrap();
        assert_eq!(
            load_saved(&options(), &saved),
            usual_with(&[
                ("mode", text("manual")),
                ("size", OptionValue::Number(18.0)),
                ("limit", OptionValue::Number(30.0)),
                ("images", OptionValue::Bool(false)),
            ])
        );
    }
}
