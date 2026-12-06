use laravel_admin::{Condition, field};
use serde_json::{Value, json};

/// The cases the frontend's evaluator passes too (`packages/core/src/form/condition.test.ts`), so both sides
/// agree on what a condition means.
const CASES: &str = include_str!("../packages/core/src/form/condition-cases.json");

#[test]
fn rust_and_the_frontend_agree_on_every_case() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    assert!(cases.len() > 40);
    for case in cases {
        let condition: Condition = serde_json::from_value(case["condition"].clone()).unwrap();
        let values = case["values"].as_object().unwrap();
        assert_eq!(
            condition.eval(values),
            case["expected"].as_bool().unwrap(),
            "{}",
            case["name"]
        );
        assert_eq!(
            serde_json::to_value(&condition).unwrap(),
            case["condition"],
            "{}",
            case["name"]
        );
    }
}

#[test]
fn builders_write_the_wire_format() {
    let condition = field("status").eq("published") & (field("kind").is_in(["a", "b"]) | !field("title").blank());
    assert_eq!(
        serde_json::to_value(&condition).unwrap(),
        json!({
            "op": "and",
            "conditions": [
                { "op": "eq", "field": "status", "value": "published" },
                {
                    "op": "or",
                    "conditions": [
                        { "op": "in", "field": "kind", "values": ["a", "b"] },
                        { "op": "not", "condition": { "op": "blank", "field": "title" } },
                    ],
                },
            ],
        })
    );
    assert_eq!(
        condition.fields().into_iter().collect::<Vec<_>>(),
        ["kind", "status", "title"]
    );
}

#[test]
fn combinators_flatten_and_cancel() {
    let both = field("a").eq(1).and(field("b").eq(2)).and(field("c").eq(3));
    assert_eq!(
        serde_json::to_value(&both).unwrap()["conditions"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(!!field("a").filled(), field("a").filled());
    assert_eq!(field("a").not_in([1]), !field("a").is_in([1]));
    assert_eq!(field("a").is_false(), field("a").ne(true));
}
