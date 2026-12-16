// Stand-in for Claude CLI. Only synthetic data is used by the integration test.
use std::io::Read;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args[0], "--safe-mode");
    assert!(std::path::Path::new("linked-project.txt").is_file());
    if args[1] == "auth" {
        println!("{}", r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty"}"#);
        return;
    }
    assert!(args.windows(2).any(|pair| pair == ["--tools", "Read,Glob,Grep"]));
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    assert!(input.contains("checkout"));
    assert!(!input.contains("\"samples\"") && !input.contains("source_marker"));
    let source = std::fs::read_to_string("checkout.rs").unwrap();
    assert!(source[5100..].contains("source_marker"));
    let resumed = args.windows(2).any(|pair| pair == ["--resume", "analysis123"]);
    println!("{}", if resumed {
        r#"{"type":"result","session_id":"analysis123","structured_output":{"intent":"clear","current":"","background":"","outcome":"Apply shipping discount","business_rules":[{"basis":"source","rule":"Discount","path":"checkout.rs","excerpt":"source_marker"}],"ready":true,"report":"OK","tester_summary":"OK","questions":[]}}"#
    } else {
        r#"{"type":"result","session_id":"analysis123","structured_output":{"intent":"missing","current":"Checkout","background":"","outcome":"","ready":false,"report":"Clarify","tester_summary":"Clarify","questions":["What should change?"]}}"#
    });
}
