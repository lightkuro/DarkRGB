use std::sync::Mutex;

use darkrgb_core::{Blend, Mood};

use super::*;
use crate::commands::Command;

/// An engine with an empty show and assistants switched on.
fn engine() -> Arc<Shared> {
    let mut show = Show::default();
    show.layers.clear();
    let shared = Shared::new(show, None, None);
    let on = Command::SetExtension {
        extension: Extension::Assistants,
        on: true,
    };
    shared.execute(&on).unwrap();
    shared
}

fn text(result: &Value) -> String {
    result["content"][0]["text"].as_str().unwrap_or_default().to_string()
}

fn does(shared: &Arc<Shared>, tool: &str, given: Value) -> String {
    let result = shared.assistant_call(tool, given);
    assert_eq!(result["isError"], false, "{tool}: {}", text(&result));
    text(&result)
}

fn refuses(shared: &Arc<Shared>, tool: &str, given: Value) -> String {
    let result = shared.assistant_call(tool, given);
    assert_eq!(result["isError"], true, "{tool}: {}", text(&result));
    text(&result)
}

fn lay_out(shared: &Arc<Shared>) {
    does(
        shared,
        "set_layout",
        json!({ "lights": [
            { "name": "Shelf", "leds": 60, "x": 0, "y": 0, "group": "Desk" },
            { "name": "Panel", "columns": 16, "rows": 16, "x": 0, "y": 0.5 },
        ]}),
    );
}

#[test]
fn it_does_nothing_until_it_is_switched_on() {
    let shared = Shared::new(Show::default(), None, None);
    let said = refuses(&shared, "get_show", json!({}));
    assert!(
        said.contains("AI assistants are switched off in Settings, Extensions"),
        "{said}"
    );
    assert!(shared.assistant.lock().unwrap().last.is_none());
}

#[test]
fn a_layout_is_made_from_names_places_and_shapes() {
    let shared = engine();
    // Tried first, nothing changes, and there is a picture.
    let lights = json!([
        { "name": "Shelf", "leds": 60, "points": [[0, 0], [2, 0], [2, 1]] },
        { "name": "Star", "leds": 50, "shape": "star", "x": 3, "y": 0.5, "width": 0.8 },
        { "name": "Panel", "columns": 16, "rows": 8, "x": 1, "y": 2, "width": 1, "rotation": 90, "group": "Desk" },
        { "name": "Pole", "leds": 30, "points": [[4, 0], [4, 2]], "group": "desk" },
    ]);
    let tried = shared.assistant_call("set_layout", json!({ "lights": lights, "try_only": true }));
    assert_eq!(tried["content"][1]["mimeType"], "image/png");
    let picture = base64::engine::general_purpose::STANDARD
        .decode(tried["content"][1]["data"].as_str().unwrap())
        .unwrap();
    assert!(picture.starts_with(b"\x89PNG"));
    assert!(shared.show.lock().unwrap().fixtures.is_empty());

    does(&shared, "set_layout", json!({ "lights": lights }));
    {
        let show = shared.show.lock().unwrap();
        let by = |name: &str| show.fixtures.iter().find(|f| f.name == name).unwrap();
        let shelf = by("Shelf");
        assert_eq!((shelf.x, shelf.y, shelf.width, shelf.height), (1.0, 0.5, 2.0, 1.0));
        let ends = shelf.pixel_positions();
        assert!(
            (ends[0][0] - 0.0).abs() < 0.05 && (ends[59][1] - 1.0).abs() < 0.05,
            "{ends:?}"
        );
        assert!(by("Star").bent() && by("Star").closed && by("Star").height == 0.8);
        // A matrix keeps its LEDs square when only its width is given.
        assert_eq!(
            (by("Panel").width, by("Panel").height, by("Panel").rotation),
            (1.0, 0.5, 90.0)
        );
        assert_eq!(by("Pole").rotation, 90.0);
        assert_eq!(show.light_groups.len(), 1, "one group, whatever its capitals");
        assert_eq!(by("Pole").group, by("Panel").group);
    }
    // By name again: moved, resized, and straight again, all as one step.
    does(
        &shared,
        "set_layout",
        json!({ "lights": [{ "name": "shelf", "leds": 90, "shape": "straight", "x": 5 }] }),
    );
    {
        let show = shared.show.lock().unwrap();
        assert_eq!(show.fixtures.len(), 4);
        assert_eq!((show.fixtures[0].x, show.fixtures[0].shape.pixel_count()), (5.0, 90));
        assert!(!show.fixtures[0].bent());
    }
    does(&shared, "undo", json!({}));
    assert_eq!(shared.show.lock().unwrap().fixtures[0].shape.pixel_count(), 60);

    for (light, said) in [
        (json!({ "name": "New" }), "a new light needs leds"),
        (json!({ "name": "New", "leds": 0 }), "between 1 and"),
        (json!({ "name": "New", "leds": 5, "rows": 5 }), "give leds for a strip"),
        (json!({ "name": "Panel", "shape": "star" }), "only a strip"),
        (
            json!({ "name": "Shelf", "shape": "dog" }),
            "shape is one of straight, circle",
        ),
        (json!({ "name": "Shelf", "colour": "red" }), "unknown field"),
    ] {
        let before = shared.show.lock().unwrap().clone();
        // Next to one that is right, neither is done.
        let given = json!({ "lights": [{ "name": "Fine", "leds": 9 }, light] });
        let error = refuses(&shared, "set_layout", given);
        assert!(error.contains(said), "{light}: {error}");
        assert_eq!(*shared.show.lock().unwrap(), before);
    }
}

#[test]
fn scenes_and_a_set_are_made_in_one_go_and_can_be_read_back_and_changed() {
    let shared = engine();
    lay_out(&shared);
    let scenes = json!([
        { "name": "Drift", "mood": "calm", "effects": [
            { "effect": "Sine wave", "settings": { "rate": "1/8", "palette": ["#f00", "#00ff00"], "Waves across": 99 } }
        ]},
        { "name": "Ring", "mood": "big", "effects": [
            { "effect": "Formula", "settings": { "bright": "pulse(r * 3 - beat, 0.3)", "colour": 0.5 }, "lights": ["Desk"] },
            { "effect": "side to side", "settings": { "split": "sides/middle", "colour": "#fff" }, "strength": 0.5,
              "only": "matrices", "follow": [{ "setting": "strength", "source": "bass", "amount": 0.5 }] }
        ]},
    ]);
    let playing = shared.show.lock().unwrap().layers.clone();
    let said = does(&shared, "create_scenes", json!({ "scenes": scenes, "set": "Mine" }));
    assert!(said.contains("waves goes from 0.5 to 6, so 99 became 6"), "{said}");
    {
        let show = shared.show.lock().unwrap();
        assert_eq!(show.layers, playing, "what plays is left alone");
        assert_eq!(show.scenes.len(), 2);
        let set = show.scene_sets.iter().find(|s| s.name == "Mine").unwrap().id;
        assert!(show.scenes.iter().all(|s| s.set == Some(set)));
        assert_eq!((show.scenes[0].mood, show.scenes[1].mood), (Mood::Calm, Mood::Big));
        let wave = &show.scenes[0].layers[0];
        assert_eq!(json!(wave.params["rate"]), json!("⅛×"));
        assert_eq!(json!(wave.params["palette"]), json!("#ff0000,#00ff00"));
        let ring = &show.scenes[1].layers;
        assert_eq!(json!(ring[0].params["colour"]), json!("0.5"));
        assert_eq!(ring[0].targets, vec![show.light_groups[0].id]);
        assert_eq!((ring[0].blend, ring[1].blend), (Blend::Normal, Blend::Add));
        assert_eq!(ring[1].links.len(), 1);
        let mut ids: Vec<u32> = show.scenes.iter().flat_map(|s| &s.layers).map(|l| l.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), 3, "each effect has an id of its own");
        assert!(show.validate().is_ok());
    }
    // Read back, a scene can be sent again as it is and comes out the same.
    let told: Value = serde_json::from_str(&does(&shared, "get_show", json!({ "scene": "ring" }))).unwrap();
    let mut again = told.clone();
    again.as_object_mut().unwrap().remove("set");
    let refused = refuses(&shared, "create_scenes", json!({ "scenes": [again] }));
    assert!(refused.contains("already a scene called \"Ring\""), "{refused}");
    does(&shared, "create_scenes", json!({ "scenes": [again], "replace": true }));
    let after: Value = serde_json::from_str(&does(&shared, "get_show", json!({ "scene": "Ring" }))).unwrap();
    assert_eq!(after, told);
    assert_eq!(shared.show.lock().unwrap().scenes.len(), 2);

    for (effect, said) in [
        (json!({ "effect": "Sine" }), "near it are: Sine wave"),
        (json!({ "effect": "Zorp" }), "list_effects has them all"),
        (
            json!({ "effect": "Swell", "settings": { "speed": 1 } }),
            "Swell: it has no setting \"speed\"; it has palette, rate, depth",
        ),
        (
            json!({ "effect": "Swell", "settings": { "rate": "3x" } }),
            "rate is one of 4×, 2×",
        ),
        (
            json!({ "effect": "Swell", "settings": { "depth": "deep" } }),
            "depth is a number from 0 to 1",
        ),
        (
            json!({ "effect": "Swell", "settings": { "palette": "mud" } }),
            "no palette called \"mud\"",
        ),
        (
            json!({ "effect": "Swell", "settings": { "palette": ["#ff0000"] } }),
            "2 to 8 colours, not 1",
        ),
        (
            json!({ "effect": "Formula", "settings": { "bright": "wave(x" } }),
            "no ) to close it",
        ),
        (
            json!({ "effect": "Swell", "lights": ["Lamp"] }),
            "no light called \"Lamp\"; there are: Shelf, Panel",
        ),
        (
            json!({ "effect": "Swell", "blend": "x", "follow": [{ "setting": "rate", "source": "bass", "amount": 1 }] }),
            "rate is not a number",
        ),
    ] {
        let error = refuses(
            &shared,
            "create_scenes",
            json!({ "scenes": [{ "name": "Bad", "effects": [effect] }] }),
        );
        assert!(error.contains(said), "{effect}: {error}");
    }
    assert_eq!(shared.show.lock().unwrap().scenes.len(), 2, "nothing half made");
    // A list written as text, as smaller models do.
    let loose = json!({ "scenes": r#"[{"name":"Loose","effects":[{"effect":"Swell"}]}]"# });
    does(&shared, "create_scenes", loose);
}

#[test]
fn a_draft_is_tried_and_what_is_wrong_with_it_is_said() {
    let shared = engine();
    let error = refuses(&shared, "preview", json!({ "effects": [{ "effect": "Swell" }] }));
    assert!(error.contains("no lights yet"), "{error}");
    lay_out(&shared);
    let before = shared.show.lock().unwrap().clone();
    let tries = |effects: Value| does(&shared, "preview", json!({ "effects": effects, "picture": false }));

    let good = tries(json!([{ "effect": "Sine wave" }]));
    assert!(
        good.contains("nothing wrong found") && good.contains("Shelf (60 LEDs)"),
        "{good}"
    );
    assert!(good.contains("beat 0.50: "), "colours in words: {good}");
    let flashing = tries(json!([{ "effect": "Formula", "settings": { "bright": "pulse(beat * 4, 0.5)" } }]));
    assert!(
        flashing.contains("flashes 8 times a second and this show's limit is 3"),
        "{flashing}"
    );
    let partly = tries(json!([{ "effect": "Sine wave", "lights": ["Shelf"] }]));
    assert!(
        partly.contains("Panel stays dark: none of the effects play on it"),
        "{partly}"
    );
    let still = tries(json!([{ "effect": "Solid colour" }]));
    assert!(still.contains("nothing moves"), "{still}");
    let white = tries(json!([{ "effect": "Formula", "settings": { "palette": ["#fff", "#fff"], "bright": "1" } }]));
    assert!(white.contains("are white"), "{white}");

    let seen = shared.assistant_call("preview", json!({ "effects": [{ "effect": "Swell" }] }));
    assert_eq!(seen["content"][1]["type"], "image");
    assert_eq!(*shared.show.lock().unwrap(), before, "trying changes nothing");
    assert!(refuses(&shared, "preview", json!({})).contains("one or the other"));
}

#[test]
fn the_show_is_checked_scene_by_scene() {
    let shared = engine();
    lay_out(&shared);
    let scenes = json!([
        { "name": "Good", "mood": "calm", "effects": [{ "effect": "Sine wave" }] },
        { "name": "Half", "mood": "calm", "effects": [{ "effect": "Sine wave", "lights": ["Panel"] }] },
    ]);
    does(&shared, "create_scenes", json!({ "scenes": scenes, "set": "Pair" }));
    let said = does(&shared, "check_show", json!({}));
    assert!(said.contains("Checked 2 scenes: 1 fine, 1 with something"), "{said}");
    assert!(
        said.contains("\"Half\": Shelf stays dark") && !said.contains("\"Good\":"),
        "{said}"
    );
    assert!(
        said.contains("Set \"Pair\": no steady scene") && said.contains("no big scene"),
        "{said}"
    );
}

#[test]
fn a_formula_is_tried_on_its_own() {
    let shared = engine();
    let good = does(&shared, "check_formula", json!({ "formula": "wave(x - beat)" }));
    assert!(
        good.contains("beat 0.0: 1.00") && good.contains("from 0.00 to 1.00"),
        "{good}"
    );
    assert!(
        !good.contains("never changes") && !good.contains("same all over"),
        "{good}"
    );
    let flat = does(&shared, "check_formula", json!({ "formula": "2" }));
    assert!(
        flat.contains("never changes") && flat.contains("same all over") && flat.contains("always full"),
        "{flat}"
    );
    let bad = refuses(&shared, "check_formula", json!({ "formula": "wave(speed)" }));
    assert!(bad.contains("there is no \"speed\""), "{bad}");
}

#[test]
fn it_plays_removes_and_takes_back_only_what_it_did() {
    let shared = engine();
    lay_out(&shared);
    does(
        &shared,
        "create_scenes",
        json!({ "scenes": [{ "name": "One", "effects": [{ "effect": "Swell" }] }] }),
    );
    does(
        &shared,
        "play",
        json!({ "scene": "One", "run": "playing", "brightness": 0.5 }),
    );
    let playing: Value = serde_json::from_str(&does(&shared, "get_show", json!({}))).unwrap();
    assert_eq!(
        (playing["scene_playing"].as_str(), playing["run"].as_str()),
        (Some("One"), Some("playing"))
    );
    assert_eq!(playing["lights"][0]["name"], "Shelf");
    assert!(!playing.to_string().contains("address"), "addresses are not given out");

    assert!(refuses(&shared, "remove", json!({ "scenes": ["Two"] })).contains("there are: One"));
    does(&shared, "remove", json!({ "scenes": ["One"], "groups": ["Desk"] }));
    assert!(shared.show.lock().unwrap().scenes.is_empty());
    does(&shared, "undo", json!({}));
    assert_eq!(shared.show.lock().unwrap().scenes.len(), 1);

    // Something changed by hand is not the assistant's to undo.
    let by_hand = Command::AddLayer {
        effect: "solid".into(),
        group: None,
        targets: None,
    };
    does(&shared, "remove", json!({ "groups": ["Desk"] }));
    shared.execute(&by_hand).unwrap();
    let kept = shared.show.lock().unwrap().clone();
    assert!(refuses(&shared, "undo", json!({})).contains("ask the person"));
    assert_eq!(*shared.show.lock().unwrap(), kept);
    // The person can undo the assistant's work as any other.
    shared.execute(&Command::Undo).unwrap();
    shared.execute(&Command::Undo).unwrap();
    assert_eq!(shared.show.lock().unwrap().light_groups.len(), 1);
}

#[test]
fn everything_it_lists_is_described_and_does_something() {
    let shared = engine();
    let list = tools::list();
    let all = list.as_array().unwrap();
    assert_eq!(all.len(), 13);
    for tool in all {
        let name = tool["name"].as_str().unwrap();
        assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
        assert!(tool["description"].as_str().unwrap().len() > 30, "{name}");
        for needed in tool["inputSchema"]["required"].as_array().unwrap() {
            assert!(
                !tool["inputSchema"]["properties"][needed.as_str().unwrap()].is_null(),
                "{name}"
            );
        }
        let said = text(&shared.assistant_call(name, json!({})));
        assert!(!said.contains("there is no tool"), "{name}");
    }
    let effects = does(&shared, "list_effects", json!({}));
    assert!(effects.contains("Sine wave: ") && effects.contains("## Write your own"));
    assert!(does(&shared, "list_effects", json!({ "search": "fire" })).contains("Fire"));
    let described = does(&shared, "describe_effects", json!({ "effects": ["Formula", "swell"] }));
    assert!(described.contains("smoothstep(p, q, n)") && described.contains("- depth (Depth): number, 0 to 1"));
    assert!(does(&shared, "list_palettes", json!({})).contains("ocean: #020b2a"));
    // The examples given for formulas can all be read.
    let examples = described.split("Examples of bright: ").nth(1).unwrap();
    for formula in [
        "wave(x * 2 - beat)",
        "near(tri(beat / 4), x, 0.15)",
        "pulse(r * 3 - beat, 0.3)",
        "(rand(floor(x * 20) + floor(beat) * 31) > 0.7) * (1 - saw(beat))",
        "y > 1 - bass",
        "light / lights",
    ] {
        assert!(examples.contains(formula), "{formula}");
        assert!(darkrgb_core::formula::Formula::read(formula).is_ok(), "{formula}");
    }
}

#[test]
fn a_formula_typed_by_hand_is_kept_and_what_is_wrong_is_said() {
    let shared = engine();
    let add = Command::AddLayer {
        effect: "formula".into(),
        group: None,
        targets: None,
    };
    shared.execute(&add).unwrap();
    let layer = shared.show.lock().unwrap().layers[0].id;
    let types = |text: &str| {
        shared
            .execute(&Command::SetParam {
                layer,
                param: "bright".into(),
                value: darkrgb_core::ParamValue::Text(text.into()),
            })
            .unwrap()
    };
    assert!(types("wave(x").unwrap().contains("no ) to close"));
    assert_eq!(
        json!(shared.show.lock().unwrap().layers[0].params["bright"]),
        json!("wave(x")
    );
    assert!(types("wave(x").is_some(), "said again when nothing changed");
    assert_eq!(types("wave(x)"), None);
}

/// Everything a client sends, and what comes back.
fn talk(lines: &[Value]) -> Vec<Value> {
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let input: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let kept = Kept::default();
    let call =
        |tool: &str, given: Value| json!({ "content": [{ "type": "text", "text": format!("{tool}\n{given}") }] });
    protocol::serve(input.as_bytes(), kept.clone(), call).unwrap();
    let bytes = kept.0.lock().unwrap().clone();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn it_speaks_the_newest_protocol() {
    let meta = json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28" });
    let said = talk(&[
        json!({ "jsonrpc": "2.0", "id": "d", "method": "server/discover", "params": { "_meta": meta } }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": { "_meta": meta } }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "_meta": meta, "name": "undo", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": "1900-01-01" } } }),
    ]);
    let by = |id: Value| said.iter().find(|m| m["id"] == id).unwrap();
    let found = &by(json!("d"))["result"];
    assert_eq!(found["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(found["resultType"], "complete");
    assert_eq!(found["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "darkrgb");
    let listed = &by(json!(2))["result"];
    assert_eq!(
        (listed["resultType"].as_str(), listed["cacheScope"].as_str()),
        (Some("complete"), Some("public"))
    );
    assert_eq!(listed["tools"].as_array().unwrap().len(), 13);
    assert_eq!(by(json!(3))["result"]["content"][0]["text"], "undo\n{}");
    assert_eq!(by(json!(4))["error"]["code"], -32022);
    assert_eq!(by(json!(4))["error"]["data"]["supported"], json!(["2026-07-28"]));
}

#[test]
fn it_speaks_the_older_ones_with_their_handshake() {
    let said = talk(&[
        json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {} } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "nothing" } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/list" }),
        json!([{ "jsonrpc": "2.0", "id": 5, "method": "ping" }, { "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "play" } }]),
        json!({ "nonsense": true }),
        json!({ "jsonrpc": "2.0", "id": 9, "method": "initialize", "params": { "protocolVersion": "3000-01-01" } }),
    ]);
    assert_eq!(said.len(), 8, "the notification is not answered: {said:?}");
    let by = |id: i64| said.iter().find(|m| m["id"] == id).unwrap();
    assert_eq!(by(0)["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(by(0)["result"]["serverInfo"]["name"], "darkrgb");
    assert!(
        by(1)["result"].get("resultType").is_none(),
        "what older clients do not know is left out"
    );
    assert_eq!(by(2)["result"], json!({}));
    assert_eq!(
        (by(3)["error"]["code"].as_i64(), by(4)["error"]["code"].as_i64()),
        (Some(-32602), Some(-32601))
    );
    let batch = said.iter().find(|m| m.is_array()).unwrap();
    assert_eq!(batch.as_array().unwrap().len(), 2);
    assert_eq!(
        said.iter().find(|m| m["id"].is_null() && m.is_object()).unwrap()["error"]["code"],
        -32600
    );
    assert_eq!(
        by(9)["result"]["protocolVersion"],
        "2025-11-25",
        "the newest it has of those"
    );
}
