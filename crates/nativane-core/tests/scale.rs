//! The numbers of a Slider and a ProgressBar, through the public interface.

use nativane_core::{Scale, SliderMove, progress_shown};

fn moved(scale: Scale, value: f64, moves: &[SliderMove]) -> Vec<f64> {
    let mut value = value;
    moves
        .iter()
        .map(|by| {
            value = scale.moved(value, *by);
            value
        })
        .collect()
}

#[test]
fn a_step_is_counted_from_the_minimum_and_has_its_decimals() {
    let tenths = Scale::new(0.0, 1.0, 0.1);
    let three = [SliderMove::Forward; 3];
    assert_eq!(moved(tenths, 0.0, &three), [0.1, 0.2, 0.3]);
    assert_eq!(tenths.shown(0.1 + 0.2), 0.3);
    assert_eq!(tenths.moved(0.3, SliderMove::Back), 0.2);

    let odd = Scale::new(0.05, 1.0, 0.1);
    assert_eq!(moved(odd, 0.05, &three), [0.15, 0.25, 0.35]);
    let quarters = Scale::new(-1.0, 1.0, 0.25);
    assert_eq!(moved(quarters, -0.25, &three), [0.0, 0.25, 0.5]);
    assert!(quarters.shown(-0.1).is_sign_positive(), "no -0");
}

#[test]
fn a_value_is_shown_as_the_nearest_allowed_one() {
    let scale = Scale::new(10.0, 100.0, 7.0);
    for (value, shown) in [
        (-5.0, 10.0),
        (10.0, 10.0),
        (13.0, 10.0),
        (13.5, 17.0),
        (30.0, 31.0),
        // 94 is the last step, and the maximum is allowed beside it.
        (94.0, 94.0),
        (96.0, 94.0),
        (97.0, 100.0),
        (1000.0, 100.0),
    ] {
        assert_eq!(scale.shown(value), shown, "{value}");
    }
}

#[test]
fn an_arrow_is_a_step_and_a_page_a_tenth_of_the_range() {
    let scale = Scale::new(0.0, 100.0, 1.0);
    let moves = [
        SliderMove::Forward,
        SliderMove::PageForward,
        SliderMove::Back,
        SliderMove::PageBack,
        SliderMove::End,
        SliderMove::Forward,
        SliderMove::Start,
        SliderMove::PageBack,
    ];
    assert_eq!(
        moved(scale, 30.0, &moves),
        [31.0, 41.0, 40.0, 30.0, 100.0, 100.0, 0.0, 0.0]
    );
}

#[test]
fn the_maximum_is_reached_when_it_is_no_step() {
    let scale = Scale::new(0.0, 100.0, 7.0);
    let moves = [
        SliderMove::Forward,
        SliderMove::Back,
        SliderMove::Back,
        SliderMove::Forward,
        SliderMove::Forward,
    ];
    assert_eq!(moved(scale, 98.0, &moves), [100.0, 98.0, 91.0, 98.0, 100.0]);
}

#[test]
fn a_page_is_never_shorter_than_a_step() {
    let scale = Scale::new(0.0, 100.0, 30.0);
    assert_eq!(scale.moved(30.0, SliderMove::PageForward), 60.0);
    assert_eq!(scale.moved(30.0, SliderMove::PageBack), 0.0);
}

#[test]
fn a_step_wider_than_the_range_leaves_the_two_limits() {
    let scale = Scale::new(0.0, 5.0, 8.0);
    assert_eq!(scale.shown(2.0), 0.0);
    assert_eq!(scale.shown(3.0), 5.0);
    assert_eq!(scale.moved(0.0, SliderMove::Forward), 5.0);
    assert_eq!(scale.moved(5.0, SliderMove::Back), 0.0);
}

#[test]
fn without_steps_an_arrow_is_a_hundredth_of_the_range() {
    let scale = Scale::new(0.0, 1.0, 0.0);
    assert_eq!(scale.shown(0.123456), 0.123456);
    let moves = [SliderMove::Forward; 3];
    assert_eq!(moved(scale, 0.05, &moves), [0.06, 0.07, 0.08]);
    assert_eq!(scale.moved(0.5, SliderMove::PageForward), 0.6);
    assert_eq!(scale.moved(1.0, SliderMove::Forward), 1.0);
}

/// The numbers near a large minimum are far apart, which no arrow may get stuck
/// in.
#[test]
fn an_arrow_always_moves_on_to_the_next_number() {
    let from = |minimum: f64, step: f64, value: f64, by| {
        Scale::new(minimum, minimum + 1000.0 * step, step).moved(value, by)
    };
    let (back, forward) = (SliderMove::Back, SliderMove::Forward);
    assert_eq!(from(100.0, 1e-6, 100.000001, forward), 100.000002);
    assert_eq!(from(100.0, 1e-6, 100.000002, back), 100.000001);
    assert_eq!(from(1e7, 0.1, 10_000_000.1, forward), 10_000_000.2);
    assert_eq!(from(1.7e9, 0.1, 1_700_000_000.3, forward), 1_700_000_000.4);
    let all: [(f64, f64); 13] = [
        (100.0, 1e-6),
        (100.0, 1e-11),
        (-100.0, 1e-9),
        (1e7, 0.1),
        (1.7e9, 0.1),
        (1.7e9, 0.3),
        (-1.7e9, 1e-4),
        (1e15, 0.3),
        // Finer than the numbers there: each number is one step then.
        (1e15, 0.1),
        (1e17, 1.0),
        (-1e17, 7.0),
        (0.0, 0.1),
        (0.1, 0.7),
    ];
    for (minimum, step) in all {
        let end = minimum + 50.4 * step.max(minimum.abs() * f64::EPSILON);
        let scale = Scale::new(minimum, end, step);
        let mut value = minimum;
        let mut passed = vec![value];
        while value < end {
            let next = scale.moved(value, forward);
            assert!(next > value, "{value} of {minimum} and {step}");
            assert_eq!(scale.shown(next), next, "of {minimum} and {step}");
            value = next;
            passed.push(value);
            assert!(passed.len() < 500, "{passed:?}");
        }
        assert_eq!(value, end);
        // The same ones on the way back.
        while let Some(value) = passed.pop() {
            let before = scale.moved(value, back);
            assert_eq!(
                Some(&before),
                passed.last().or(Some(&minimum)),
                "from {value} of {minimum} and {step}"
            );
        }
    }
}

#[test]
fn an_empty_range_allows_the_minimum_alone() {
    for maximum in [5.0, -5.0] {
        let scale = Scale::new(5.0, maximum, 1.0);
        assert_eq!(scale.limits(), (5.0, 5.0));
        for value in [-10.0, 5.0, 10.0] {
            assert_eq!(scale.shown(value), 5.0);
        }
        assert_eq!(scale.moved(5.0, SliderMove::Forward), 5.0);
        assert_eq!(scale.moved(5.0, SliderMove::End), 5.0);
        assert_eq!(scale.fraction(5.0), 0.0);
        assert_eq!(scale.at(0.5), 5.0);
    }
}

#[test]
fn very_large_and_very_small_ranges_stay_numbers() {
    let all = Scale::new(f64::MIN, f64::MAX, 1.0);
    assert_eq!(all.fraction(0.0), 0.5);
    assert_eq!(all.at(1.0), f64::MAX);
    assert_eq!(all.at(0.0), f64::MIN);
    assert_eq!(all.shown(1e300), 1e300);
    assert!(all.moved(0.0, SliderMove::PageForward) > 1e307);
    assert!(all.moved(0.0, SliderMove::Forward).is_finite());

    let tiny = Scale::new(0.0, 4e-20, 1e-20);
    assert_eq!(tiny.shown(2.1e-20), 2e-20);
    assert_eq!(tiny.moved(2e-20, SliderMove::Forward), 3e-20);
    assert_eq!(tiny.fraction(1e-20), 0.25);

    assert_eq!(all.factor(), 0.5);
    assert_eq!(tiny.factor(), 1.0);
    assert_eq!(tiny.arrow(), 1e-20);
    assert_eq!(Scale::new(0.0, 50.0, 0.0).arrow(), 0.5);
    let fine = Scale::new(0.0, 1e300, 1e-300);
    assert_eq!(fine.shown(5e299), 5e299);
}

#[test]
fn a_position_is_a_fraction_of_the_range() {
    let scale = Scale::new(-50.0, 50.0, 5.0);
    assert_eq!(scale.fraction(0.0), 0.5);
    assert_eq!(scale.fraction(80.0), 1.0);
    assert_eq!(scale.at(0.26), -25.0);
    assert_eq!(scale.at(2.0), 50.0);
    assert_eq!(scale.count(), Some(20));
    // The last step is shorter, so steps cannot be positions.
    assert_eq!(Scale::new(0.0, 100.0, 7.0).count(), None);
    assert_eq!(Scale::new(0.0, 1.0, 0.1).count(), Some(10));
    assert_eq!(Scale::new(0.0, 1.0, 0.0).count(), None);
    assert_eq!(Scale::new(0.0, 1e300, 1e-300).count(), None);
}

#[test]
fn a_number_outside_the_limits_cannot_be_chosen() {
    let scale = Scale::new(0.0, 100.0, 5.0);
    assert_eq!(scale.chosen(32.0), Ok(30.0));
    assert_eq!(scale.chosen(100.0), Ok(100.0));
    for outside in [-0.1, 100.1, f64::NAN] {
        let message = scale.chosen(outside).unwrap_err().to_string();
        assert!(message.contains("0 to 100"), "{message}");
    }
}

#[test]
fn a_progress_bar_shows_a_part_of_its_maximum() {
    for (value, maximum, shown) in [
        (60.0, 100.0, 0.6),
        (3.0, 4.0, 0.75),
        (-1.0, 4.0, 0.0),
        (5.0, 4.0, 1.0),
        (1.0, 0.0, 0.0),
        (-1.0, -4.0, 0.0),
    ] {
        assert_eq!(
            progress_shown(value, maximum),
            shown,
            "{value} of {maximum}"
        );
    }
}

/// From 2^53 steps on they cannot be counted any more, and they are finer than
/// the numbers: every key still goes where the architecture document says.
#[test]
fn steps_too_many_to_count_move_to_the_next_number() {
    let scale = Scale::new(0.0, 1.0, 1e-16);
    for from in [0.6, 0.95, 0.999] {
        assert_eq!(scale.shown(from), from);
        assert_eq!(scale.moved(from, SliderMove::Forward), from.next_up());
        assert_eq!(scale.moved(from, SliderMove::Back), from.next_down());
    }
    assert_eq!(scale.moved(0.95, SliderMove::Forward), 0.9500000000000001);
    assert_eq!(scale.moved(0.95, SliderMove::PageForward), 1.0);
    assert_eq!(scale.moved(0.95, SliderMove::PageBack), 0.85);
    assert_eq!(scale.moved(0.95, SliderMove::Start), 0.0);
    assert_eq!(scale.moved(0.95, SliderMove::End), 1.0);
    assert_eq!(scale.moved(1.0, SliderMove::Forward), 1.0);
    assert_eq!(scale.chosen(0.95), Ok(0.95));

    let negative = Scale::new(-1.0, 0.0, 1e-17);
    assert_eq!(
        negative.moved(-0.5, SliderMove::Forward),
        (-0.5_f64).next_up()
    );
    assert_eq!(
        negative.moved(-0.5, SliderMove::Back),
        (-0.5_f64).next_down()
    );
    assert_eq!(negative.moved(-1.0, SliderMove::Back), -1.0);
}

/// Far from the minimum there can be more than 2^53 steps before a number that
/// is much larger than a step: the steps are not finer than the numbers there.
#[test]
fn steps_beyond_counting_stay_steps_where_numbers_are_finer() {
    let scale = Scale::new(-1e16, 1e16, 1.0);
    assert_eq!(scale.shown(0.4), 0.0);
    assert_eq!(scale.shown(0.5), 1.0);
    assert_eq!(scale.chosen(-2.4), Ok(-2.0));
    assert_eq!(scale.moved(1.0, SliderMove::Forward), 2.0);
    assert_eq!(scale.moved(1.0, SliderMove::Back), 0.0);
    assert_eq!(scale.moved(0.4, SliderMove::Forward), 1.0);
    assert_eq!(scale.moved(0.0, SliderMove::PageForward), 2e15);
    assert_eq!(scale.moved(0.0, SliderMove::PageBack), -2e15);
    // Out there the numbers are two apart.
    assert_eq!(
        scale.moved(-1e16, SliderMove::Forward),
        (-1e16_f64).next_up()
    );
}

#[test]
fn without_steps_an_arrow_still_moves_where_a_hundredth_is_no_number() {
    let scale = Scale::new(1e17, 1e17 + 64.0, 0.0);
    let next = 1e17_f64.next_up();
    assert_eq!(scale.moved(1e17, SliderMove::Forward), next);
    assert_eq!(scale.moved(next, SliderMove::Back), 1e17);
}
