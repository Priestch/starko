use crate::ir::{Program, SetterId, Slot, lower};
use crate::parser::{Expr, Node, parse};

fn program(source: &str) -> Program {
    lower(parse(source).unwrap()).unwrap()
}
fn root(index: usize) -> Slot {
    Slot { block: 0, index }
}

#[test]
fn precedence_and_text_whitespace() {
    let template = parse("<Text>合计： ${a + b * 2 === 4} 元</Text>").unwrap();
    let Node::Text(_, parts) = template.root else {
        panic!()
    };
    assert_eq!(parts[0], Expr::String("合计： ".into()));
    assert_eq!(parts[2], Expr::String(" 元".into()));
    let Expr::Binary("===", sum, _) = &parts[1] else {
        panic!()
    };
    let Expr::Binary("+", _, product) = &**sum else {
        panic!()
    };
    assert!(matches!(**product, Expr::Binary("*", _, _)));
}

#[test]
fn reads_are_inverted_and_deduplicated_per_writer() {
    let p = program(
        r#"<let/a=1><let/b=2><View>
        <Text>${a} + ${a}</Text><Text>${a + b}</Text>
        <Button title="Copy" onPress() { b = a } />
    </View>"#,
    );
    assert_eq!(p.blocks[0].affected(root(0)).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(p.blocks[0].affected(root(1)).collect::<Vec<_>>(), [1]);
}

#[test]
fn update_plan_groups_exact_reads_after_inlining_and_preserves_mount_order() {
    use crate::update::Route::Direct;
    let p = lower(
        crate::official::decode(include_str!(
            "../experiments/08-update-plan/Intersection.syntax.json"
        ))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(p.updates.routes, [Direct(vec![0]), Direct(vec![0])]);
    assert_eq!(p.updates.groups.len(), 1);
    assert_eq!(p.updates.groups[0].reads, [root(0), root(1)].into());
    assert_eq!(p.updates.groups[0].writers, [0, 1]);
    assert!(p.updates.derive.is_empty());
    let js = p.emit();
    assert_eq!(js.matches("queue(scope, group0_0);").count(), 2);
    assert_eq!(js.matches("function group0_0(scope)").count(), 1);
    let mount = js.split_once("function App()").unwrap().1;
    assert!(!mount.contains("group0_0"));
    assert!(mount.find("write0_0(scope)").unwrap() < mount.find("write0_1(scope)").unwrap());
    assert_eq!(
        p.emit_with_runtime("../../nsh-marko-rt.js"),
        include_str!("../experiments/08-update-plan/Intersection.js")
    );
}

#[test]
fn update_plan_does_not_merge_overlapping_sets_or_duplicate_a_read() {
    use crate::update::Route::Direct;
    let p = program(
        "<let/a=1><let/b=2><View><Text>${a + b}</Text><Text>${a}</Text><Text>${b + a + a}</Text><Text>${b}</Text><Text>Static</Text></View>",
    );
    assert_eq!(p.updates.routes, [Direct(vec![0, 1]), Direct(vec![0, 2])]);
    assert_eq!(p.updates.groups.len(), 3);
    assert_eq!(p.updates.groups[0].writers, [0, 2]);
    assert_eq!(p.updates.groups[1].writers, [1]);
    assert_eq!(p.updates.groups[2].writers, [3]);
    assert!(p.emit().contains("queue(scope, write0_1);"));
    assert!(!p.emit().contains("function group0_1"));
}

#[test]
fn update_plan_keeps_derived_gates_distinct_from_inputs() {
    let p = lower(
        crate::official::decode(include_str!(
            "../experiments/08-update-plan/Retained.syntax.json"
        ))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(p.updates.derive, [2]);
    assert_eq!(p.updates.groups[0].reads, [root(2)].into());
    assert_eq!(p.updates.groups[0].writers, [0, 2]);
    assert_eq!(p.updates.groups[1].writers, [1]);
    let js = p.emit();
    assert_eq!(js.matches("if (changed2)").count(), 1);
    assert!(!js.contains("function group0_"));
    assert_eq!(
        p.emit_with_runtime("../../nsh-marko-rt.js"),
        include_str!("../experiments/08-update-plan/Retained.js")
    );
}

#[test]
fn update_plan_never_coalesces_dynamic_regions_or_their_children() {
    let p = program(
        "<let/x=1><View><Text>${x}</Text><if(x)><Text>${x}</Text><Text>${x}</Text></if><Text>${x}</Text></View>",
    );
    assert_eq!(p.updates.groups.len(), 3);
    assert_eq!(
        p.updates.routes[0],
        crate::update::Route::Direct(vec![0, 1, 2])
    );
    assert!(!p.emit().contains("function group0_"));
    assert!(
        p.emit()
            .contains("function update1(scope) {\n  write1_0(scope);\n  write1_1(scope);")
    );
}

#[test]
fn event_only_reads_do_not_schedule_rendering() {
    let p = program(r#"<let/a=1><Button title="Only" onPress() { a++ } />"#);
    assert_eq!(p.blocks[0].affected(root(0)).count(), 0);
    assert!(!p.emit().contains("queue(scope,"));
}

#[test]
fn shadowed_loop_parameter_stays_local_but_outer_read_bubbles_up() {
    let p = program(
        "<let/item=7><let/n=3><View><for|item| of=[1,2]><if(item < n)><Text>${item}</Text></if></for></View>",
    );
    assert_eq!(p.blocks[0].affected(root(0)).count(), 0);
    assert_eq!(p.blocks[0].affected(root(1)).count(), 1);
    assert_eq!(p.blocks[1].captures, [root(1)].into());
    assert_eq!(p.blocks[2].captures, [Slot { block: 1, index: 1 }].into());
}

#[test]
fn reject_unknown_duplicate_or_read_only_bindings() {
    for (src, expected) in [
        ("<Text>${missing}</Text>", "unknown binding"),
        ("<let/a=1><let/a=2><View></View>", "duplicate state"),
        (
            r#"<View><for|x| of=[1]><Button title="Bad" onPress() { x++ } /></for></View>"#,
            "read-only",
        ),
        ("<View><for|x,x| of=[]></for></View>", "duplicate parameter"),
    ] {
        assert!(lower(parse(src).unwrap()).unwrap_err().contains(expected));
    }
}

#[test]
fn syntax_error_points_to_offending_line() {
    assert!(
        parse("<View>\n  <Text>${a + }</Text></View>")
            .unwrap_err()
            .starts_with("2:")
    );
    assert!(parse("<View><if(true)></for></View>").is_err());
}

#[test]
fn derived_chain_is_ordered_before_shared_writer() {
    let doc = crate::official::decode(
        r#"{
        "version":1,
        "declarations":[
          {"kind":"let","name":"a","init":{"number":1}},
          {"kind":"let","name":"b","init":{"number":2}},
          {"kind":"const","name":"twice","init":{"mul":[{"read":"a"},{"number":2}]}},
          {"kind":"const","name":"total","init":{"add":[{"read":"twice"},{"read":"b"}]}},
          {"kind":"let","name":"snapshot","init":{"read":"total"}}
        ],
        "root":{"view":[
          {"text":[{"value":{"read":"a"}},{"value":{"read":"total"}}]},
          {"button":{"title":"Keep","actions":[{"target":"snapshot","value":{"add":[{"read":"snapshot"},{"read":"twice"}]}}]}}
        ]}
    }"#,
    )
    .unwrap();
    let p = lower(doc).unwrap();
    assert_eq!(p.bindings[2].derived_from, Some([root(0)].into()));
    assert_eq!(p.bindings[3].derived_from, Some([root(1), root(2)].into()));
    assert!(p.bindings[4].derived_from.is_none());
    assert_eq!(p.updates.routes[4], crate::update::Route::Direct(vec![]));
    assert_eq!(p.blocks[0].writers[0].reads, [root(0), root(3)].into());
    let js = p.emit();
    assert_eq!(js.matches("queue(scope, update0);").count(), 2);
    assert!(!js.contains("function set2("));
    let twice = js.find("const next = (scope[0] * 2)").unwrap();
    let total = js.find("const next = (scope[2] + scope[1])").unwrap();
    let render = js
        .find("if (changed0 || changed3) write0_0(scope);")
        .unwrap();
    assert!(twice < total && total < render);
}

#[test]
fn reject_unsupported_json_and_invalid_const_bindings() {
    let src = r#"{"version":1,"declarations":[{"kind":"const","name":"x","init":{"number":1}}],
        "root":{"button":{"title":"Bad","actions":[{"target":"x","value":{"number":2}}]}}}"#;
    let decode = crate::official::decode;
    assert!(
        lower(decode(src).unwrap())
            .unwrap_err()
            .contains("read-only const")
    );
    for name in ["x", "missing"] {
        let invalid = src.replace(r#""number":1"#, &format!(r#""read":"{name}""#));
        assert!(
            lower(decode(&invalid).unwrap())
                .unwrap_err()
                .contains("unknown binding")
        );
    }
    for invalid in [
        src.replace("version\":1", "version\":2"),
        src.replace("number", "eval"),
        src.replace("\"x\"", "\"x\\nfoo\""),
    ] {
        assert!(decode(&invalid).is_err());
    }
}

fn forwarding_fixture() -> serde_json::Value {
    serde_json::json!({
        "version": 2,
        "declarations": [
            {"kind":"let", "name":"a", "init":{"number":0}},
            {"kind":"let", "name":"b", "init":{"number":1}}
        ],
        "root": {"view":[
            {"call":{"tag":"pass-through", "value":{"read":"a"}}},
            {"call":{"tag":"pass-through", "value":{"read":"b"}}},
            {"call":{"tag":"leaf-text", "value":{"read":"a"}}}
        ]},
        "modules": {
            "pass-through": {"declarations":[], "root":{"call":{"tag":"leaf-text", "value":{"input":"value"}}}},
            "leaf-text": {"declarations":[], "root":{"text":[{"input":"value"}]}}
        }
    })
}

#[test]
fn forwarding_specializes_each_call_before_slot_allocation() {
    let src = forwarding_fixture().to_string();
    let p = lower(crate::official::decode(&src).unwrap()).unwrap();
    assert_eq!(p.blocks.len(), 1);
    assert_eq!(p.blocks[0].affected(root(0)).collect::<Vec<_>>(), [0, 2]);
    assert_eq!(p.blocks[0].affected(root(1)).collect::<Vec<_>>(), [1]);
    let flat = program(
        "<let/a=0><let/b=1><View><Text>${a}</Text><Text>${b}</Text><Text>${a}</Text></View>",
    );
    assert_eq!(p.emit(), flat.emit());
}

#[test]
fn forwarding_rejects_unproven_edges_instead_of_erasing_behavior() {
    use serde_json::json;
    for (pointer, replacement, expected) in [
        (
            "/modules/pass-through/root/call/tag",
            json!("pass-through"),
            "cyclic",
        ),
        (
            "/modules/pass-through/root/call/tag",
            json!("not-defined"),
            "missing component",
        ),
        (
            "/modules/pass-through/root/call/value",
            json!({"read":"a"}),
            "must forward",
        ),
        (
            "/modules/pass-through/root/call/value/input",
            json!("other"),
            "must forward",
        ),
        (
            "/modules/leaf-text/root/text/0/input",
            json!("other"),
            "must forward",
        ),
        (
            "/modules/leaf-text/root/text",
            json!([{"literal":"prefix"},{"input":"value"}]),
            "must forward",
        ),
        (
            "/modules/pass-through/declarations",
            json!([{"kind":"let","name":"s","init":{"number":0}}]),
            "local declarations",
        ),
        (
            "/root/view/0/call/value",
            json!({"input":"value"}),
            "root binding",
        ),
        (
            "/root/view/0/call/value/read",
            json!("missing"),
            "unknown binding",
        ),
        ("/version", json!(1), "require syntax version 2"),
    ] {
        let mut fixture = forwarding_fixture();
        *fixture.pointer_mut(pointer).unwrap() = replacement;
        let err = crate::official::decode(&fixture.to_string())
            .and_then(lower)
            .unwrap_err();
        assert!(err.contains(expected), "{pointer}: {err}");
    }
}

fn stateful_fixture() -> serde_json::Value {
    serde_json::json!({
        "version":3,
        "declarations":[{"kind":"let","name":"local0_count","init":{"number":7}}],
        "root":{"view":[
            {"instance":{"tag":"my-card","title":"same"}},
            {"instance":{"tag":"my-card","title":"same"}},
            {"text":[{"value":{"read":"local0_count"}}]}
        ]},
        "modules":{"my-card":{
            "declarations":[
                {"kind":"let","name":"count","init":{"number":0}},
                {"kind":"const","name":"next","init":{"add":[{"read":"count"},{"number":1}]}}
            ],
            "root":{"view":[
                {"text":[{"input":"title"},{"value":{"read":"next"}}]},
                {"button":{"title":[{"literal":"+1"}],"actions":[{"target":"count","value":{"read":"next"}}]}}
            ]}
        }}
    })
}

#[test]
fn static_instances_rename_declarations_reads_and_writes_without_capture() {
    use crate::ir::Op;
    let doc = crate::official::decode(&stateful_fixture().to_string()).unwrap();
    let p = lower(doc).unwrap();
    assert_eq!(p.blocks.len(), 1);
    assert_eq!(p.bindings.len(), 5);
    assert_ne!(p.bindings[0].name, p.bindings[1].name);
    assert_eq!(p.bindings[2].derived_from, Some([root(1)].into()));
    assert_eq!(p.bindings[4].derived_from, Some([root(3)].into()));
    let block = &p.blocks[0];
    assert_eq!(block.writers[0].reads, [root(2)].into());
    assert_eq!(block.writers[2].reads, [root(4)].into());
    assert_eq!(block.writers[4].reads, [root(0)].into());
    let actions: Vec<_> = block
        .mount
        .iter()
        .filter_map(|op| match op {
            Op::Press(_, actions) => Some(&actions[0]),
            _ => None,
        })
        .collect();
    assert_eq!(
        actions,
        [
            &(SetterId::Root(1), Expr::Read(root(2))),
            &(SetterId::Root(3), Expr::Read(root(4)))
        ]
    );
}

#[test]
fn reject_accidental_capture_in_both_directions_and_dynamic_labels() {
    use serde_json::json;
    for (path, value, expected) in [
        (
            "/modules/my-card/declarations/0/init",
            json!({"read":"local0_count"}),
            "unknown binding",
        ),
        (
            "/modules/my-card/root/view/1/button/actions/0/target",
            json!("local0_count"),
            "unknown binding",
        ),
        (
            "/modules/my-card/root/view/1/button/actions/0/target",
            json!("next"),
            "read-only const",
        ),
        (
            "/root/view/1",
            json!({"text":[{"value":{"read":"local0_count_"}}]}),
            "unknown binding",
        ),
        (
            "/modules/my-card/root/view/1/button/title",
            json!([{"value":{"read":"count"}}]),
            "static button",
        ),
        (
            "/modules/my-card/root/view/0",
            json!({"instance":{"tag":"my-card","title":"nested"}}),
            "root call site",
        ),
        (
            "/modules/my-card/root/view/0/text/0/input",
            json!("missing"),
            "unsupported input",
        ),
    ] {
        let mut fixture = stateful_fixture();
        *fixture.pointer_mut(path).unwrap() = value;
        let err = crate::official::decode(&fixture.to_string())
            .and_then(lower)
            .unwrap_err();
        assert!(err.contains(expected), "{path}: {err}");
    }
}

#[test]
fn alias_chain_uses_one_slot_and_no_derived_update_pass() {
    let mut json = serde_json::json!({
        "version":1,"declarations":[
            {"kind":"let","name":"x","init":{"number":1}},
            {"kind":"const","name":"a","init":{"read":"x"}},
            {"kind":"const","name":"b","init":{"read":"a"}}
        ],
        "root":{"view":[
            {"text":[{"value":{"read":"b"}},{"value":{"read":"x"}}]},
            {"button":{"title":"Copy","actions":[{"target":"x","value":{"read":"b"}}]}}
        ]}
    });
    let compile =
        |json: &serde_json::Value| crate::official::decode(&json.to_string()).and_then(lower);
    let p = compile(&json).unwrap();
    assert_eq!(p.bindings.len(), 1);
    assert_eq!(p.blocks[0].writers[0].reads, [root(0)].into());
    let direct = program(
        r#"<let/x=1><View><Text>${x}${x}</Text><Button title="Copy" onPress() { x = x } /></View>"#,
    );
    assert_eq!(p.emit(), direct.emit());
    for target in ["a", "b"] {
        json["root"]["view"][1]["button"]["actions"][0]["target"] = target.into();
        assert_eq!(
            compile(&json).unwrap_err(),
            format!("read-only const `{target}`")
        );
    }
}

#[test]
fn derived_alias_uses_its_owner_not_its_source_and_let_is_a_snapshot() {
    let p = lower(
        crate::official::decode(
            r#"{
        "version":1,"declarations":[
            {"kind":"let","name":"x","init":{"number":1}},
            {"kind":"const","name":"a","init":{"read":"x"}},
            {"kind":"const","name":"y","init":{"add":[{"read":"a"},{"number":0}]}},
            {"kind":"const","name":"b","init":{"read":"y"}},
            {"kind":"const","name":"c","init":{"read":"b"}},
            {"kind":"let","name":"snapshot","init":{"read":"c"}}
        ],
        "root":{"view":[
            {"text":[{"value":{"read":"c"}},{"value":{"read":"snapshot"}}]},
            {"button":{"title":"Copy","actions":[{"target":"snapshot","value":{"read":"c"}}]}}
        ]}
    }"#,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(p.bindings.len(), 3);
    assert_eq!(p.bindings[1].derived_from, Some([root(0)].into()));
    assert_eq!(p.bindings[2].init, Expr::Read(root(1)));
    assert_eq!(p.bindings[2].derived_from, None);
    assert_eq!(p.blocks[0].writers[0].reads, [root(1), root(2)].into());
    assert!(p.emit().contains("set2(scope, scope[1]);"));
}

#[test]
fn chain_inlines_to_the_same_writer_as_direct_arithmetic() {
    let chain = lower(
        crate::official::decode(include_str!(
            "../experiments/07-semantic-ir/Chain.syntax.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let direct = program(
        r#"<let/count=0><View><Text>${count * 2 + 1}</Text><Button title="+1" onPress() { count++ } /></View>"#,
    );
    assert_eq!(chain.bindings.len(), 1);
    assert_eq!(chain.blocks[0].writers[0].reads, [root(0)].into());
    assert_eq!(chain.emit(), direct.emit());
}

#[test]
fn dead_consumers_do_not_block_inlining_through_aliases() {
    let src = r#"{"version":1,"declarations":[
        {"kind":"let","name":"unused","init":{"number":7}},
        {"kind":"let","name":"x","init":{"number":1}},
        {"kind":"const","name":"y","init":{"mul":[{"read":"x"},{"number":2}]}},
        {"kind":"const","name":"dead","init":{"add":[{"read":"y"},{"read":"unused"}]}},
        {"kind":"const","name":"alsoDead","init":{"read":"dead"}},
        {"kind":"const","name":"a","init":{"read":"y"}},
        {"kind":"const","name":"b","init":{"read":"a"}}],
        "root":{"text":[{"value":{"add":[{"read":"b"},{"number":1}]}}]}}"#;
    let compile = |s| crate::official::decode(s).and_then(lower);
    let p = compile(src).unwrap();
    assert_eq!(
        p.emit(),
        program("<let/x=1><Text>${x * 2 + 1}</Text>").emit()
    );
    let invalid = src.replace(r#""read":"unused""#, r#""read":"missing""#);
    assert_eq!(compile(&invalid).unwrap_err(), "unknown binding `missing`");
}

#[test]
fn inline_inputs_feed_a_shared_derived_slot_and_a_one_time_snapshot() {
    let doc = crate::official::decode(include_str!(
        "../experiments/07-semantic-ir/Shared.syntax.json"
    ))
    .unwrap();
    let p = lower(doc).unwrap();
    assert_eq!(
        p.bindings
            .iter()
            .map(|b| b.name.as_str())
            .collect::<Vec<_>>(),
        ["count", "step", "snapshot"]
    );
    assert_eq!(p.bindings[1].derived_from, Some([root(0)].into()));
    assert_eq!(p.bindings[2].derived_from, None);
    assert_eq!(p.blocks[0].writers[0].reads, [root(1), root(2)].into());
    let js = p.emit();
    assert!(js.contains("const next = ((scope[0] * 2) + 1)"));
    assert!(js.contains("(scope[1] + scope[1])"));
    assert_eq!(js.matches("(scope[0] + 10)").count(), 1);
}

#[test]
fn unsupported_sections_keep_initializers_and_still_check_names() {
    // Even an unread initializer may throw outside the pure numeric subset.
    let p = program("<let/bad=(1).slice(0,1)><Text>static</Text>");
    assert!(p.emit().contains("(1).slice(0, 1)"));
    let p = program("<let/unused=1><View><if(true)></if></View>");
    assert_eq!(p.bindings.len(), 1);
    let err = lower(parse("<let/a=[]><Text>${missing}</Text>").unwrap()).unwrap_err();
    assert_eq!(err, "unknown binding `missing`");
}

#[test]
fn semantic_probes_match_generated_entries() {
    for (json, js, slots) in [
        (
            include_str!("../experiments/07-semantic-ir/Timing.syntax.json"),
            include_str!("../experiments/07-semantic-ir/Timing.js"),
            15,
        ),
        (
            include_str!("../experiments/07-semantic-ir/Chain.syntax.json"),
            include_str!("../experiments/07-semantic-ir/Chain.js"),
            9,
        ),
    ] {
        let p = lower(crate::official::decode(json).unwrap()).unwrap();
        assert_eq!(p.blocks[0].slots, slots);
        assert_eq!(p.emit_with_runtime("../../nsh-marko-rt.js"), js);
    }
}

#[test]
fn v4_shared_backend_matches_both_teaching_entries() {
    for (json, source) in [
        (
            include_str!("../experiments/09-control-flow/Counter.syntax.json"),
            include_str!("../Counter.marko"),
        ),
        (
            include_str!("../experiments/09-control-flow/ControlFlow.syntax.json"),
            include_str!("../ControlFlow.marko"),
        ),
    ] {
        let p = lower(crate::official::decode(json).unwrap()).unwrap();
        assert_eq!(p.emit(), program(source).emit());
    }
}

#[test]
fn v4_mixed_preserves_shadowing_derivation_and_event_timing() {
    let template = || {
        crate::official::decode(include_str!(
            "../experiments/09-control-flow/Mixed.syntax.json"
        ))
        .unwrap()
    };
    assert!(crate::semantic::analyze(template()).is_err());
    let p = lower(template()).unwrap();
    assert_eq!(p.updates.derive, [4, 5]);
    assert_eq!(p.bindings[6].name, "local0_selected");
    assert_eq!(p.blocks[2].captures, [root(2), root(3), root(4)].into());
    let item = Slot { block: 2, index: 1 };
    assert_eq!(p.blocks[3].captures, [root(4), item].into());
    let js = p.emit_with_runtime("../../nsh-marko-rt.js");
    assert!(js.contains("set3(scope[0][0], scope[1]);"));
    assert!(js.contains("set6(scope, (+scope[6] + 1));"));
    assert_eq!(js, include_str!("../experiments/09-control-flow/Mixed.js"));
}

#[test]
fn v4_rejects_invalid_regions_and_writes_even_without_node_frontend() {
    use serde_json::json;
    let base = json!({"version":4,"declarations":[
        {"kind":"let","name":"items","init":{"array":[{"number":1}]}},
        {"kind":"const","name":"alias","init":{"read":"items"}}
    ],"root":{"view":[{"for":{"params":["x"],"source":{"read":"items"},"body":[
        {"button":{"title":[{"value":{"read":"x"}}],"actions":[{"target":"items","value":{"array":[]}}]}}
    ]}}]}});
    let compile =
        |doc: serde_json::Value| crate::official::decode(&doc.to_string()).and_then(lower);
    let p = compile(base.clone()).unwrap();
    assert!(p.blocks[1].captures.is_empty());
    for (pointer, value, expected) in [
        ("/root/view/0/for/params", json!([]), "optional index"),
        (
            "/root/view/0/for/params",
            json!(["x", "x"]),
            "duplicate parameter",
        ),
        (
            "/root/view/0/for/params",
            json!(["x", "i", "all"]),
            "optional index",
        ),
        (
            "/root/view/0/for/source",
            json!({"read":"x"}),
            "unknown binding",
        ),
        (
            "/root/view/0/for/body/0/button/actions/0/target",
            json!("x"),
            "read-only loop",
        ),
        (
            "/root/view/0/for/body/0/button/actions/0/target",
            json!("alias"),
            "read-only const",
        ),
        (
            "/root/view/0/for/body/0/button/actions/0/value",
            json!({"increment":"x"}),
            "standalone update",
        ),
        (
            "/root/view/0/for/body/0",
            json!({"view":[{"instance":{"tag":"a-b","title":"A"}}]}),
            "missing component",
        ),
        (
            "/root/view/0/for/body/0",
            json!({"call":{"tag":"a-b","value":{"read":"x"}}}),
            "fixed lifetime",
        ),
        (
            "/root",
            json!({"if":{"test":{"bool":true},"body":[{"text":[]}]}}),
            "host root",
        ),
        (
            "/declarations/0/init",
            json!({"spread":{"array":[]}}),
            "array element",
        ),
        ("/version", json!(1), "version 4"),
    ] {
        let mut doc = base.clone();
        *doc.pointer_mut(pointer).unwrap() = value;
        let error = compile(doc).unwrap_err();
        assert!(error.contains(expected), "{pointer}: {error}");
    }
}

#[test]
fn v4_loop_inside_fixed_instance_cannot_capture_renamed_local() {
    let doc = serde_json::json!({"version":4,"declarations":[],"root":{"instance":{"tag":"a-b","title":"A"}},
        "modules":{"a-b":{"declarations":[{"kind":"let","name":"n","init":{"number":3}}],
            "root":{"view":[{"for":{"params":["local0_n"],"source":{"array":[{"number":4}]},
                "body":[{"text":[{"value":{"read":"n"}},{"value":{"read":"local0_n"}}]}]}}]}}}});
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    assert_eq!(
        p.blocks[1].writers[0].reads,
        [root(0), Slot { block: 1, index: 1 }].into()
    );
}

#[test]
fn v10_dynamic_instances_own_row_state_and_reset_on_remount() {
    use serde_json::json;
    let doc = json!({
        "version": 4,
        "declarations": [{"kind":"let","name":"show","init":{"bool":true}}],
        "root": {"view": [
            {"button": {"title": [{"literal":"Toggle"}],
                "actions": [{"target":"show","value":{"not":{"read":"show"}}}]}},
            {"if": {"test": {"read":"show"}, "body": [{"instance": {"tag":"c-c","title":"A"}}]}}
        ]},
        "modules": {"c-c": {
            "declarations": [
                {"kind":"let","name":"n","init":{"number":0}},
                {"kind":"let","name":"m","init":{"read":"n"}}
            ],
            "root": {"view": [
                {"text": [{"value":{"read":"n"}}]},
                {"button": {"title": [{"literal":"Go"}],
                    "actions": [{"target":"n","value":{"increment":"n"}}]}}
            ]}
        }}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    // The instance's declarations never became root bindings.
    assert!(p.bindings.iter().all(|b| b.name != "n" && b.name != "m"));
    assert_eq!(p.locals.len(), 2);
    assert_eq!(
        (
            p.locals[0].block,
            p.locals[0].slot,
            p.locals[0].name.as_str()
        ),
        (1, 3, "n")
    );
    assert_eq!(
        (
            p.locals[1].block,
            p.locals[1].slot,
            p.locals[1].name.as_str()
        ),
        (1, 4, "m")
    );
    let js = p.emit();
    assert!(js.contains("  scope[3] = 0; // n\n  scope[4] = scope[3]; // m"));
    assert!(js.contains("function set1_3(scope, value) { // n"));
    assert!(js.contains("queue(scope, write1_0);"));
    // The event closure addresses the row scope itself, not the root.
    assert!(js.contains("set1_3(scope, (+scope[3] + 1));"));
    // Region reads stay outer-only: private slots never leak into captures.
    assert!(p.blocks[1].captures.is_empty());
}

#[test]
fn v10_dynamic_instances_reject_const_outer_reads_and_forwarding() {
    use serde_json::json;
    let base = json!({
        "version": 4,
        "declarations": [{"kind":"let","name":"show","init":{"bool":true}}],
        "root": {"view": [
            {"if": {"test": {"read":"show"}, "body": [{"instance": {"tag":"c-c","title":"A"}}]}}
        ]},
        "modules": {"c-c": {
            "declarations": [{"kind":"let","name":"n","init":{"number":0}}],
            "root": {"view": [{"text": [{"value":{"read":"n"}}]}]}
        }}
    });
    let compile =
        |doc: serde_json::Value| crate::official::decode(&doc.to_string()).and_then(lower);
    for (pointer, value, expected) in [
        (
            "/modules/c-c/declarations/0/kind",
            json!("const"),
            "const needs a fixed lifetime",
        ),
        (
            "/modules/c-c/root/view/0/text/0/value",
            json!({"read":"show"}),
            "unknown binding",
        ),
        (
            "/root/view/0/if/body/0",
            json!({"call":{"tag":"c-c","value":{"read":"show"}}}),
            "fixed lifetime",
        ),
        (
            "/modules/c-c/declarations",
            json!([
                {"kind":"let","name":"n","init":{"number":0}},
                {"kind":"let","name":"n","init":{"number":1}}
            ]),
            "duplicate state",
        ),
        (
            "/modules/c-c/declarations/0/init",
            json!({"read":"later"}),
            "unknown binding",
        ),
    ] {
        let mut doc = base.clone();
        *doc.pointer_mut(pointer).unwrap() = value;
        let error = compile(doc).unwrap_err();
        assert!(error.contains(expected), "{pointer}: {error}");
    }
}

#[test]
fn v11_input_props_are_per_row_slots_refreshed_on_update() {
    use serde_json::json;
    let doc = json!({
        "version": 4,
        "declarations": [
            {"kind":"let","name":"items","init":{"array":[
                {"object":[{"key":"price","value":{"number":3}},{"key":"qty","value":{"number":1}}]}
            ]}},
            {"kind":"const","name":"total","init":{"sum":[{"read":"items"},"x",{
                "mul":[{"member":[{"local":"x"},"price"]},{"member":[{"local":"x"},"qty"]}]}]}}
        ],
        "root": {"view":[
            {"text":[{"value":{"read":"total"}}]},
            {"for":{"params":["x","i"],"source":{"read":"items"},"body":[
                {"instance":{"tag":"c-i","item":{"read":"x"}}}
            ]}}
        ]},
        "modules": {"c-i": {"declarations": [], "root": {"view": [
            {"text":[{"value":{"member":[{"input":["item"]},"price"]}}]}
        ]}}}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    assert_eq!(p.bindings[1].name, "total");
    assert_eq!(p.bindings[1].derived_from, Some([root(0)].into()));
    let row_block = 1;
    assert_eq!(p.blocks[row_block].inputs.len(), 1);
    let (slot, value) = &p.blocks[row_block].inputs[0];
    assert_eq!(
        *value,
        Expr::Read(Slot {
            block: row_block,
            index: 1
        })
    );
    // Inputs are read-only refresh slots, not settable state.
    assert!(p.locals.is_empty());
    // The input reads the row's own param, so nothing leaks into captures.
    assert!(p.blocks[row_block].captures.is_empty());
    let js = p.emit();
    assert!(js.contains("(__acc, x) => __acc + (((x).price * (x).qty))"));
    assert!(js.contains(&format!("  scope[{slot}] = scope[1];")));
}

#[test]
fn v11_rejects_misplaced_inputs_locals_and_double_props() {
    use serde_json::json;
    let base = json!({
        "version": 4,
        "declarations": [{"kind":"let","name":"items","init":{"array":[]}}],
        "root": {"view": [
            {"text":[{"literal":"header"}]},
            {"for":{"params":["x"],"source":{"read":"items"},"body":[
                {"instance":{"tag":"c-i","item":{"read":"x"}}}
            ]}}
        ]},
        "modules": {"c-i": {"declarations": [], "root": {"view": [
            {"text":[{"value":{"member":[{"input":["item"]},"price"]}}]}
        ]}}}
    });
    let compile =
        |doc: serde_json::Value| crate::official::decode(&doc.to_string()).and_then(lower);
    for (pointer, value, expected) in [
        (
            "/root/view/1/for/body/0/instance",
            json!({"tag":"c-i","title":"A","item":{"read":"x"}}),
            "expected a static title or an item prop",
        ),
        (
            "/modules/c-i/root/view/0",
            json!({"view":[{"text":[{"value":{"local":"x"}}]}]}),
            "not bound here",
        ),
        (
            "/modules/c-i/root/view/0",
            json!({"view":[{"text":[{"value":{"member":[{"input":["other"]},"x"]}}]}]}),
            "unsupported input",
        ),
    ] {
        let mut doc = base.clone();
        *doc.pointer_mut(pointer).unwrap() = value;
        let error = compile(doc).unwrap_err();
        assert!(error.contains(expected), "{pointer}: {error}");
    }
    // A static call site cannot take an item prop at all.
    let err = compile(json!({
        "version": 4, "declarations": [], "root": {"instance": {"tag":"c-i","item":{"read":"items"}}},
        "modules": {"c-i": {"declarations": [], "root": {"view": []}}}
    })).unwrap_err();
    assert!(
        err.contains("input props require a dynamic call site"),
        "{err}"
    );
}

#[test]
fn generated_entries_match_sources() {
    for (src, js) in [
        (
            include_str!("../Counter.marko"),
            include_str!("../RustCounter.js"),
        ),
        (
            include_str!("../ControlFlow.marko"),
            include_str!("../RustControlFlow.js"),
        ),
    ] {
        let output = program(src).emit();
        assert_eq!(output, js, "regenerate with cargo run");
        for forbidden in ["signal(", "computed(", "effect(", "memo(", "bindProp("] {
            assert!(!output.contains(forbidden));
        }
    }
}
