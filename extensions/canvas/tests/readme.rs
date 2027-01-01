//! The pages of the canvas on crates.io and PyPI show the programs that are tested.

#[test]
fn the_readmes_have_the_chart_of_the_examples() {
    let shown = [
        (
            include_str!("../README.md"),
            include_str!("../examples/chart.rs"),
        ),
        (
            include_str!("../python/README.md"),
            include_str!("../examples/chart.py"),
        ),
    ];
    for (readme, program) in shown {
        // A checkout on Windows may have other line ends.
        let plain = |text: &str| text.replace("\r\n", "\n");
        assert!(plain(readme).contains(&format!("\n{}```\n", plain(program))));
    }
}
