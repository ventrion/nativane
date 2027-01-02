//! The pages of the canvas on crates.io, PyPI, npm and NuGet show the programs that are tested.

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
        (
            include_str!("../typescript/README.md"),
            include_str!("../typescript/examples/chart.ts"),
        ),
        (
            include_str!("../csharp/README.md"),
            include_str!("../csharp/examples/chart/Program.cs"),
        ),
    ];
    for (readme, program) in shown {
        // Without the marks of what the guide shows. A checkout on Windows may have other
        // line ends, which `lines` takes away. A mark that is taken out may leave more
        // blank lines than the formatter of the page allows, so a run of them is one.
        let is_mark = |line: &&str| {
            let line = line.trim_start().trim_start_matches(['/', '#', ' ']);
            line.starts_with("snippet: ") || line.starts_with("end: ")
        };
        let squeeze = |mut lines: Vec<&str>| {
            lines.dedup_by(|one, before| one.is_empty() && before.is_empty());
            lines.join("\n")
        };
        let program = squeeze(program.lines().filter(|line| !is_mark(line)).collect());
        assert!(!readme.lines().any(|line| is_mark(&line)));
        let readme = squeeze(readme.lines().collect());
        assert!(readme.contains(&format!("\n{program}\n```\n")));
    }
}
