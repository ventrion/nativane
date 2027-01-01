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
        // Without the marks of what the guide shows. A checkout on Windows may have other
        // line ends, which `lines` takes away.
        let is_mark = |line: &&str| {
            let line = line.trim_start().trim_start_matches(['/', '#', ' ']);
            line.starts_with("snippet: ") || line.starts_with("end: ")
        };
        let program: Vec<&str> = program.lines().filter(|line| !is_mark(line)).collect();
        let readme: Vec<&str> = readme.lines().collect();
        assert!(!readme.iter().any(is_mark));
        assert!(
            readme
                .join("\n")
                .contains(&format!("\n{}\n```\n", program.join("\n")))
        );
    }
}
