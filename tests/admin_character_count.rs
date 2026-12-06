use laravel_admin::{Form, TextInput};
use serde_json::json;

fn props(input: TextInput) -> serde_json::Value {
    let form = Form::make().field(input);
    serde_json::to_value(&form).unwrap()["fields"][0]["props"].clone()
}

#[test]
fn a_counter_is_shown_only_when_the_field_asks_for_it() {
    assert_eq!(
        props(TextInput::make("name").max_length(255)),
        json!({ "inputType": "text", "maxLength": 255 })
    );
    assert_eq!(
        props(TextInput::make("name").max_length(255).character_count()),
        json!({ "inputType": "text", "maxLength": 255, "characterCount": true })
    );
}
