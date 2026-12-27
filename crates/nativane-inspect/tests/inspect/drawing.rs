//! The answer tells of what the platform shows after the last turn, also on one
//! that draws later. `draw` stands for its next picture.

use std::cell::Cell;
use std::rc::Rc;

use nativane_core::{EventKind, Moment, NodeId, PropertyId, WidgetKind};
use nativane_inspect::protocol::{ActionResult, Error, Issues, MethodResult, Node, Tree, codes};

use crate::support::{Asked, Ui};

/// Two windows, "main" with the button "wider" that makes the column "box" 50
/// wider, and "other" with the button "apart".
struct Slow {
    ui: Ui,
    main: NodeId,
    other: NodeId,
    column: NodeId,
}

const WIDER: &str = r#"{"target":"wider","action":"click"}"#;
const NODE: &str = r#"{"target":"box"}"#;

fn slow() -> Slow {
    let ui = Ui::new();
    ui.headless.draw_later();
    let (main, outer) = ui.window("main");
    let column = ui.add(outer, WidgetKind::Column, "box", "");
    ui.set(
        column,
        PropertyId::Width,
        nativane_core::Length::px(100.0).unwrap(),
    );
    let button = ui.add(column, WidgetKind::Button, "wider", "Wider");
    let (app, width) = (ui.app.clone(), Cell::new(100.0));
    let wider = move |_: &_| {
        width.set(width.get() + 50.0);
        let width = nativane_core::Length::px(width.get()).unwrap();
        app.set(column, PropertyId::Width, width).unwrap();
    };
    ui.app.set_handler(button, EventKind::Click, wider).unwrap();
    let (other, inside) = ui.window("other");
    ui.add(inside, WidgetKind::Button, "apart", "Apart");
    Slow {
        ui,
        main,
        other,
        column,
    }
}

impl Slow {
    /// Both windows are drawn.
    fn drawn() -> Slow {
        let slow = slow();
        slow.ui.headless.run().unwrap();
        slow.draw();
        slow
    }

    fn draw(&self) {
        self.ui.headless.draw(self.main);
        self.ui.headless.draw(self.other);
    }

    /// Also what is no drawing may lead to an answer.
    fn run(&self) {
        self.ui.headless.run().unwrap();
    }
}

fn is_waiting(asked: &Asked) -> bool {
    let waiting = asked.waiting();
    waiting.is_some_and(|waiting| !waiting.is_over())
}

fn tree(asked: &Asked) -> Tree {
    match asked.result() {
        Some(Ok(MethodResult::Tree(tree))) => tree,
        other => panic!("{other:?}"),
    }
}

fn node(asked: &Asked) -> Node {
    match asked.result() {
        Some(Ok(MethodResult::Node(node))) => *node,
        other => panic!("{other:?}"),
    }
}

fn issues(asked: &Asked) -> Issues {
    match asked.result() {
        Some(Ok(MethodResult::Issues(issues))) => issues,
        other => panic!("{other:?}"),
    }
}

fn action(asked: &Asked) -> ActionResult {
    match asked.result() {
        Some(Ok(MethodResult::Action(result))) => *result,
        other => panic!("{other:?}"),
    }
}

fn error(asked: &Asked) -> Error {
    match asked.result() {
        Some(Err(error)) => error,
        other => panic!("{other:?}"),
    }
}

fn width(node: &Node) -> f64 {
    node.frame.unwrap().width
}

#[test]
fn the_first_answer_waits_for_the_first_picture() {
    let slow = slow();
    let asked = [slow.ui.ask("tree", "{}"), slow.ui.ask("issues", "{}")];
    assert!(asked.iter().all(is_waiting));
    // Whoever waits has the platform draw.
    assert!(slow.ui.headless.is_drawing_wanted(slow.main));
    slow.ui.headless.draw(slow.main);
    assert!(asked.iter().all(is_waiting));
    slow.ui.headless.draw(slow.other);
    let [tree_of, issues_of] = &asked;
    let tree = tree(tree_of);
    assert!(tree.roots.iter().all(|root| !root.outdated));
    let found = &tree.roots[0].children[0].children[0];
    assert_eq!((found.id.as_str(), width(found)), ("box", 100.0));
    let issues = issues(issues_of);
    assert_eq!((issues.issues, issues.outdated), (vec![], vec![]));
    assert!(!asked.iter().any(is_waiting));
    // Nothing has changed since.
    assert!(slow.ui.ask("tree", "{}").result().is_some());
}

#[test]
fn an_answer_after_an_action_waits_for_the_change() {
    let slow = Slow::drawn();
    let clicked = slow.ui.ask("action", WIDER);
    let (seen, found) = (slow.ui.ask("node", NODE), slow.ui.ask("issues", "{}"));
    assert!(is_waiting(&clicked) && is_waiting(&seen) && is_waiting(&found));
    slow.draw();
    assert!(action(&clicked).node.is_some_and(|node| !node.outdated));
    let seen = node(&seen);
    assert_eq!((width(&seen), seen.outdated), (150.0, false));
    assert_eq!(issues(&found).issues, []);
}

#[test]
fn without_a_picture_the_answer_says_that_it_may_be_old() {
    let slow = Slow::drawn();
    let give_up = |asked: &Asked| {
        assert!(is_waiting(asked));
        let waiting = asked.waiting().unwrap();
        waiting.give_up(&slow.ui.app);
        assert!(waiting.is_over());
        // Not a second time.
        waiting.give_up(&slow.ui.app);
    };
    let clicked = slow.ui.ask("action", WIDER);
    give_up(&clicked);
    assert!(action(&clicked).node.unwrap().outdated);
    let seen = slow.ui.ask("node", NODE);
    give_up(&seen);
    let seen = node(&seen);
    assert_eq!((width(&seen), seen.outdated), (100.0, true));
    let found = slow.ui.ask("issues", "{}");
    give_up(&found);
    assert_eq!(issues(&found).outdated, ["main"]);
    let all = slow.ui.ask("tree", "{}");
    // From another thread, it takes a turn.
    let waiting = all.waiting().unwrap().clone();
    std::thread::spawn(move || waiting.expire()).join().unwrap();
    assert!(is_waiting(&all) && slow.ui.app.is_turn_requested());
    slow.ui.app.run_turn().unwrap();
    assert!(!is_waiting(&all));
    let roots = tree(&all).roots;
    assert_eq!((roots[0].outdated, roots[1].outdated), (true, false));
    // Told once, not at every node.
    assert!(!roots[0].children[0].outdated);
    // The picture comes after all, with nobody left to answer.
    slow.draw();
    assert!(all.result().is_none());
}

#[test]
fn a_node_waits_only_for_its_own_window() {
    let slow = Slow::drawn();
    slow.ui.set(
        slow.column,
        PropertyId::Padding,
        nativane_core::Insets::uniform(1.0).unwrap(),
    );
    let apart = slow.ui.ask("node", r#"{"target":"apart"}"#);
    assert!(!node(&apart).outdated);
    assert!(is_waiting(&slow.ui.ask("node", NODE)));
    // One that is not shown has nothing to draw.
    slow.ui.set(slow.main, PropertyId::Visible, false);
    assert_eq!(node(&slow.ui.ask("node", NODE)).frame, None);
    assert!(tree(&slow.ui.ask("tree", "{}")).roots[0].frame.is_none());
}

#[test]
fn a_change_while_an_answer_waits_is_waited_for_as_well() {
    let slow = Slow::drawn();
    let first = slow.ui.ask("action", WIDER);
    let seen = slow.ui.ask("node", NODE);
    // Another client.
    let second = slow.ui.ask("action", WIDER);
    // One that leaves takes nobody's answer along.
    let gone = slow.ui.ask("node", NODE);
    gone.waiting().unwrap().cancel();
    slow.draw();
    assert_eq!(width(&node(&seen)), 200.0);
    assert!(action(&first).node.is_some() && action(&second).node.is_some());
    assert!(gone.result().is_none());
}

#[test]
fn a_window_that_closes_ends_the_wait_for_it() {
    let slow = Slow::drawn();
    let clicked = slow.ui.ask("action", WIDER);
    let seen = slow.ui.ask("node", NODE);
    let all = slow.ui.ask("tree", "{}");
    slow.ui.app.close(slow.main).unwrap();
    slow.run();
    assert_eq!(action(&clicked).node, None);
    assert_eq!(error(&seen).code, codes::TARGET_NOT_FOUND);
    let roots = tree(&all).roots;
    assert_eq!(
        roots.iter().map(|root| &root.id[..]).collect::<Vec<_>>(),
        ["other"]
    );
}

#[test]
fn a_change_for_every_picture_does_not_starve_a_request() {
    let slow = Slow::drawn();
    let (app, column) = (slow.ui.app.clone(), slow.column);
    let step = Rc::new(Cell::new(0));
    let count = Rc::clone(&step);
    slow.ui.ask("action", WIDER);
    // First in line, so the change is made before a request sees the picture.
    slow.ui.app.watch(move |_, moment| {
        if moment == Moment::Drawn {
            let app = app.clone();
            count.set(count.get() + 1);
            let width = nativane_core::Length::px(200.0 + f64::from(count.get())).unwrap();
            app.poster()
                .post(move |app| app.set(column, PropertyId::Width, width).unwrap())
                .unwrap();
        }
        std::ops::ControlFlow::Continue(())
    });
    slow.draw();
    let (seen, found) = (slow.ui.ask("node", NODE), slow.ui.ask("issues", "{}"));
    while is_waiting(&seen) || is_waiting(&found) {
        assert!(step.get() < 10);
        slow.draw();
        slow.run();
    }
    // The picture is one behind the application, and right for its turn.
    let seen = node(&seen);
    assert!(!seen.outdated && width(&seen) > 200.0);
    assert_eq!(issues(&found).issues, []);
}

#[test]
fn the_end_of_the_application_drops_a_request_that_waits() {
    let Slow { ui, .. } = slow();
    let asked = ui.ask("tree", "{}");
    let waiting = asked.waiting().unwrap().clone();
    // The handler of the button holds the application.
    for root in ui.app.roots() {
        ui.app.destroy(root).unwrap();
    }
    let Ui { app, headless, .. } = ui;
    drop(app);
    drop(headless);
    assert!(waiting.is_over());
    assert!(asked.result().is_none());
}
