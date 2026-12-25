use super::evaluate;

fn wrapped(expression: &str) -> String {
    format!("@{{{expression}}} critic-deep")
}

fn nested(open: &str, depth: usize, inner: &str, close: &str) -> String {
    format!("{}{inner}{}", open.repeat(depth), close.repeat(depth))
}

#[test]
fn text_expressions_past_the_parser_stack_stay_as_kicad_leaves_them() {
    assert_eq!(evaluate(&wrapped("1+2")), "3 critic-deep");
    for depth in [10, 95] {
        assert_eq!(evaluate(&wrapped(&nested("(", depth, "1", ")"))), "1 critic-deep");
    }
    for depth in [96, 97, 98, 99, 100, 500, 2000, 100000] {
        let text = wrapped(&nested("(", depth, "1", ")"));
        assert_eq!(evaluate(&text), text);
    }
    for text in [wrapped(&format!("{}1", "-".repeat(100))), wrapped(&format!("{}1", "-".repeat(5000))), wrapped(&format!("{}1", "1^".repeat(100)))] {
        assert_eq!(evaluate(&text), text);
    }
    let deep = nested("(", 200, "1", ")");
    assert_eq!(evaluate(&format!("a @{{1+1}} b @{{{deep}}} c")), format!("a 2 b @{{{deep}}} c"));
}

#[test]
fn a_text_expression_chain_that_overflows_kicads_stack_evaluates() {
    assert_eq!(evaluate(&wrapped(&format!("{}1", "1+".repeat(5000)))), "5001 critic-deep");
    assert_eq!(evaluate(&wrapped(&format!("{}1", "1+".repeat(50000)))), "50001 critic-deep");
}
