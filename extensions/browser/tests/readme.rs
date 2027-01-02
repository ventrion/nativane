//! The pages of the browser view on PyPI, npm and NuGet show the program that is tested.

#[test]
fn the_readme_has_the_example_in_python() {
    shows(
        include_str!("../python/README.md"),
        include_str!("../examples/browser.py"),
    );
}

#[test]
fn the_readme_has_the_example_in_typescript() {
    shows(
        include_str!("../typescript/README.md"),
        include_str!("../typescript/examples/browser.ts"),
    );
}

#[test]
fn the_readme_has_the_example_in_csharp() {
    shows(
        include_str!("../csharp/README.md"),
        include_str!("../csharp/examples/browser/Program.cs"),
    );
}

fn shows(readme: &str, program: &str) {
    // Without the marks of what the guide shows. A checkout on Windows may have other line
    // ends, which `lines` takes away. A mark that is taken out may leave more blank lines
    // than the formatter of the page allows, so a run of them is one.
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
