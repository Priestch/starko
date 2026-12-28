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
    assert_eq!(block.writers[1].reads, [root(4)].into());
    assert_eq!(block.writers[2].reads, [root(0)].into());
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
            10,
        ),
        (
            include_str!("../experiments/07-semantic-ir/Chain.syntax.json"),
            include_str!("../experiments/07-semantic-ir/Chain.js"),
            4,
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
    let (slot, value, _) = &p.blocks[row_block].inputs[0];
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
fn v13_direct_region_slices_captures_and_item() {
    let p = program(include_str!("../ControlFlow.marko"));
    assert_eq!(p.blocks[0].dirty_inits.len(), 1);
    let ds = p.blocks[0].dirty_inits[0];
    let js = p.emit();
    // Root setters set distinct bits in the region's dirty slot.
    assert!(js.contains(&format!("  scope[{ds}] |= 1;\n  queue(scope, write0_1);")));
    assert!(js.contains(&format!("  scope[{ds}] |= 2;\n  queue(scope, write0_1);")));
    assert!(!js.contains(&format!("  scope[{ds}] |= 4;")));
    // update1 guards Rows text on items (bit 4) and forwards count (bit 2) to block 2.
    assert!(js.contains("function update1(scope, dirty) {\n  if (dirty & 4) write1_0(scope);\n  write1_1(scope, dirty);\n}"));
    assert!(js.contains(
        "reconcile(scope, 6, scope[0][1], create2, update2, drop2, ((dirty & 2) ? 1 : 0));"
    ));
    // update2 guards item-dependent texts on bit 1, and Selected if on item | count (1 | 2 = 3),
    // which equals possible_bits(2) so it runs whenever update2 is entered.
    assert!(js.contains("function update2(scope, dirty) {\n  if (dirty & 1) {\n    write2_0(scope);\n    write2_1(scope);\n  }\n  write2_2(scope);\n}"));
    // Block 3 has no updates -> null passed to reconcile, no update3 function.
    assert!(js.contains("create3, null, drop3);"));
    assert!(!js.contains("function update3"));
}

#[test]
fn v13_ordered_region_propagates_derived_and_outer_bits() {
    let p = lower(
        crate::official::decode(include_str!(
            "../experiments/09-control-flow/Mixed.syntax.json"
        ))
        .unwrap(),
    )
    .unwrap();
    // Ordered mode uses changed flags directly without allocating dirty_inits on root.
    assert!(p.blocks[0].dirty_inits.is_empty());
    let js = p.emit_with_runtime("../../nsh-marko-rt.js");
    // update0 passes bitmask of changed captures into write0_3.
    assert!(js.contains("write0_3(scope, (changed0 ? 1 : 0) | (changed2 ? 2 : 0) | (changed3 ? 4 : 0) | (changed4 ? 8 : 0));"));
    // update2 guards write2_0 on item (1) | prefix (2) = 3, and write2_1 on item (1) | selected (4) | size (8) = 13.
    assert!(js.contains("if (dirty & 3) write2_0(scope);"));
    assert!(js.contains("if (dirty & 13) write2_1(scope, dirty);"));
    // update3 guards write3_0 on item (2) | size (4) = 6 (all bits of if-block 3 -> unguarded).
    assert!(js.contains("function update3(scope) {\n  write3_0(scope);\n}"));
}

#[test]
fn v13_for_body_reading_only_outer_still_guards_against_item_change() {
    let p = program(
        "<let/count=0><let/items=[1]><View><for|item| of=items><Text>${count}</Text></for></View>",
    );
    let js = p.emit();
    // Changing `items` alone triggers update1 with dirty=1 (item bit), which must NOT run write1_0 (bit 2 = count).
    assert!(js.contains("function update1(scope, dirty) {\n  if (dirty & 2) write1_0(scope);\n}"));
}

#[test]
fn v13_dynamic_component_excludes_local_state_from_update_and_gates_input() {
    // Rows.marko: local `selected` writer must not run in update1.
    let rows = lower(
        crate::official::decode(include_str!(
            "../experiments/10-dynamic-components/Rows.syntax.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let rows_js = rows.emit();
    assert!(rows_js.contains("function update1(scope) {\n  write1_0(scope);\n}"));
    assert!(!rows_js.contains("update1(scope) {\n  write1_0(scope);\n  write1_1(scope);"));

    // Lifecycle.marko: branch has no outer captures and only local state -> update1 omitted, null passed.
    let lifecycle = lower(
        crate::official::decode(include_str!(
            "../experiments/10-dynamic-components/Lifecycle.syntax.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let lifecycle_js = lifecycle.emit();
    assert!(!lifecycle_js.contains("function update1"));
    assert!(lifecycle_js.contains("create1, null, drop1);"));

    // Component with item=x AND an outer capture: __input and component text only refresh when item (bit 1) changes.
    use serde_json::json;
    let doc = json!({
        "version": 4,
        "declarations": [
            {"kind": "let", "name": "items", "init": {"array": [{"object": [{"key": "name", "value": {"string": "A"}}]}]}},
            {"kind": "let", "name": "tax", "init": {"number": 10}}
        ],
        "root": {"view": [
            {"for": {"params": ["x"], "source": {"read": "items"}, "body": [
                {"view": [
                    {"instance": {"tag": "c-i", "item": {"read": "x"}}},
                    {"text": [{"value": {"read": "tax"}}]}
                ]}
            ]}}
        ]},
        "modules": {"c-i": {"declarations": [], "root": {"text": [{"value": {"member": [{"input": ["item"]}, "name"]}}]}}}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    let js = p.emit();
    assert!(js.contains("if (dirty & 1) {\n    scope[4] = scope[1];\n    write1_0(scope);\n  }"));
    assert!(js.contains("if (dirty & 2) write1_1(scope);"));
}

#[test]
fn v13_nested_region_capturing_component_local_state() {
    use serde_json::json;
    let doc = json!({
        "version": 4,
        "declarations": [{"kind": "let", "name": "items", "init": {"array": [{"number": 1}]}}],
        "root": {"view": [
            {"for": {"params": ["x"], "source": {"read": "items"}, "body": [
                {"instance": {"tag": "c-toggle", "title": "Row"}}
            ]}}
        ]},
        "modules": {"c-toggle": {
            "declarations": [{"kind": "let", "name": "open", "init": {"bool": false}}],
            "root": {"view": [
                {"button": {"title": [{"literal": "Toggle"}], "actions": [{"target": "open", "value": {"not": {"read": "open"}}}]}},
                {"if": {"test": {"read": "open"}, "body": [{"text": [{"value": {"read": "open"}}]}]}}
            ]}
        }}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    // Row block 1 captures nothing from root; block 2 captures only block 1's local `open`.
    assert!(p.blocks[1].captures.is_empty());
    assert_eq!(p.blocks[1].dirty_inits.len(), 1);
    let ds = p.blocks[1].dirty_inits[0];
    let js = p.emit();
    // Local setter sets bit 1 on block 1's dirty slot; write1_0 passes local to reconcile.
    assert!(js.contains(&format!("  scope[{ds}] |= 1;\n  queue(scope, write1_0);")));
    assert!(js.contains(&format!("  const local = scope[{ds}];\n  scope[{ds}] = 0;")));
    assert!(
        js.contains("reconcile(scope, 5, scope[3] ? [true] : [], create2, update2, drop2, local);")
    );
    // Row update1 is omitted because row has no parent-driven updates.
    assert!(!js.contains("function update1"));
    assert!(js.contains("create1, null, drop1);"));
}

#[test]
fn v13_capture_overflow_falls_back_soundly() {
    use serde_json::json;
    let decls: Vec<_> = (0..32)
        .map(|i| json!({"kind": "let", "name": format!("v{i}"), "init": {"number": i}}))
        .collect();
    let parts: Vec<_> = (1..32)
        .map(|i| json!({"value": {"read": format!("v{i}")}}))
        .collect();
    let doc = json!({
        "version": 4,
        "declarations": decls,
        "root": {"view": [
            {"if": {"test": {"read": "v0"}, "body": [{"text": parts}]}}
        ]}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    assert!(!p.block_fine(1));
    assert!(p.blocks[0].dirty_inits.is_empty());
    let js = p.emit();
    // Falls back to coarse unguarded update1(scope) and passes 1.
    assert!(js.contains("function update1(scope) {\n  write1_0(scope);\n}"));
    assert!(js.contains("create1, update1, drop1, 1);"));
}

#[test]
fn v13_static_text_and_non_escaping_locals() {
    let p = program(
        "<let/a=0><View><Text>Static</Text><Text>${a}</Text><Button title=\"Go\" onPress() { a++ } /></View>",
    );
    let js = p.emit();
    assert!(js.contains("import { element, prop, insert, text } from 'nsh:rt';"));
    assert!(js.contains("import { queue, writeText } from './nsh-marko-rt.js';"));
    assert!(js.contains("const v0 = element('view');"));
    assert!(js.contains("insert(v1, text(\"Static\"));"));
    assert!(js.contains("insert(v3, text(\"Go\"));"));
    // Static text + non-escaping view/button consume 0 extra slots beyond a (1) and dynamic text (3).
    assert_eq!(p.blocks[0].slots, 4);
    assert!(!js.contains("\"\" + \""));
}

#[test]
fn v14_else_and_else_if_emit_single_choose_with_per_branch_slicing() {
    use serde_json::json;
    let doc = json!({
        "version": 5,
        "declarations": [
            {"kind": "let", "name": "a", "init": {"bool": true}},
            {"kind": "let", "name": "b", "init": {"bool": false}},
            {"kind": "let", "name": "x", "init": {"number": 1}},
            {"kind": "let", "name": "y", "init": {"number": 2}}
        ],
        "root": {"view": [
            {"if": {
                "test": {"read": "a"},
                "body": [{"text": [{"value": {"read": "x"}}]}],
                "branches": [
                    {"test": {"read": "b"}, "body": [{"text": [{"literal": "B"}]}]},
                    {"body": [{"text": [{"value": {"read": "y"}}]}]}
                ]
            }}
        ]}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    let js = p.emit();
    assert!(js.contains(
        "import { queue, writeText, region, choose, discard } from './nsh-marko-rt.js';"
    ));
    assert!(js.contains("choose(scope, 4, next, [create1, create2, create3], [update1, null, update3], [drop1, drop2, drop3],"));
    assert!(!js.contains("function update2"));
    assert!(js.contains("function update1(scope) {\n  write1_0(scope);\n}"));
    assert!(js.contains("function update3(scope) {\n  write3_0(scope);\n}"));
}

#[test]
fn v14_multi_props_and_event_callbacks_on_dynamic_components() {
    use serde_json::json;
    let doc = json!({
        "version": 5,
        "declarations": [
            {"kind": "let", "name": "items", "init": {"array": [{"object": [{"key": "name", "value": {"string": "A"}}]}]}},
            {"kind": "let", "name": "discount", "init": {"number": 5}}
        ],
        "root": {"view": [
            {"for": {"params": ["item", "i"], "source": {"read": "items"}, "body": [
                {"instance": {
                    "tag": "row-card",
                    "props": {
                        "item": {"read": "item"},
                        "discount": {"read": "discount"},
                        "currency": {"string": "¥"}
                    },
                    "events": {
                        "onInc": [{"target": "discount", "value": {"add": [{"read": "discount"}, {"number": 1}]}}],
                        "onRemove": [{"target": "items", "value": {"array": []}}]
                    }
                }}
            ]}}
        ]},
        "modules": {"row-card": {
            "declarations": [{"kind": "let", "name": "edits", "init": {"number": 0}}],
            "root": {"view": [
                {"text": [{"input": "currency"}, {"value": {"member": [{"input": ["item"]}, "name"]}}]},
                {"text": [{"value": {"input": ["discount"]}}]},
                {"button": {"title": [{"literal": "+"}], "actions": [
                    {"target": "edits", "value": {"increment": "edits"}},
                    {"call": "onInc"}
                ]}},
                {"button": {"title": [{"literal": "x"}], "actions": [{"call": "onRemove"}]}}
            ]}
        }}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    assert_eq!(p.blocks[1].inputs.len(), 2);
    let js = p.emit();
    // Static currency prop is folded directly into the text writer.
    assert!(js.contains("\"¥\" + (scope[4]).name"));
    // Per-prop bitmask slicing: discount (bit 2) refreshes discount slot & writer; item (bit 1) refreshes item slot & writer.
    assert!(js.contains("if (dirty & 2) scope[3] = scope[0][1];"));
    assert!(js.contains("if (dirty & 1) {\n    scope[4] = scope[1];\n    write1_0(scope);\n  }"));
    assert!(js.contains("if (dirty & 2) write1_1(scope);"));
    // Callbacks inline directly to root setters without runtime closures.
    assert!(js.contains("set1_5(scope, (+scope[5] + 1));\n    set1(scope[0], (scope[0][1] + 1));"));
    assert!(js.contains("set0(scope[0], []);"));
}

#[test]
fn v14_dynamic_component_local_const_input_and_local_flush() {
    use serde_json::json;
    let doc = json!({
        "version": 5,
        "declarations": [
            {"kind": "let", "name": "items", "init": {"array": [{"object": [{"key": "price", "value": {"number": 10}}, {"key": "qty", "value": {"number": 2}}]}]}}
        ],
        "root": {"view": [
            {"for": {"params": ["item"], "source": {"read": "items"}, "body": [
                {"instance": {"tag": "c-c", "props": {"item": {"read": "item"}}}}
            ]}}
        ]},
        "modules": {"c-c": {
            "declarations": [
                {"kind": "let", "name": "likes", "init": {"number": 0}},
                {"kind": "const", "name": "subtotal", "init": {"mul": [{"member": [{"input": ["item"]}, "price"]}, {"member": [{"input": ["item"]}, "qty"]}]}},
                {"kind": "const", "name": "doubled", "init": {"mul": [{"read": "likes"}, {"number": 2}]}}
            ],
            "root": {"view": [
                {"text": [{"value": {"read": "subtotal"}}]},
                {"text": [{"value": {"read": "doubled"}}]},
                {"button": {"title": [{"literal": "+"}], "actions": [{"target": "likes", "value": {"increment": "likes"}}]}}
            ]}
        }}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    assert!(p.has_local_flush(1));
    let js = p.emit();
    // Local flush handles likes -> doubled -> write1_1.
    assert!(js.contains("function flush1(scope)"));
    assert!(js.contains("queue(scope, flush1);"));
    // Parent update1 handles item -> subtotal -> write1_0 (without touching doubled).
    assert!(js.contains("function update1(scope)"));
    assert!(js.contains("const next5 = ((scope[3]).price * (scope[3]).qty);"));
    assert!(js.contains("if (changed5) write1_0(scope);"));
}

#[test]
fn v14_nested_components_and_fixed_root_multi_props() {
    use serde_json::json;
    let doc = json!({
        "version": 5,
        "declarations": [{"kind": "let", "name": "n", "init": {"number": 1}}],
        "root": {"view": [
            {"instance": {
                "tag": "outer-box",
                "props": {"count": {"read": "n"}, "label": {"string": "Total"}},
                "events": {"onBump": [{"target": "n", "value": {"increment": "n"}}]}
            }}
        ]},
        "modules": {
            "outer-box": {
                "declarations": [],
                "root": {"instance": {
                    "tag": "inner-box",
                    "props": {"val": {"input": ["count"]}, "title": {"input": ["label"]}},
                    "events": {"onGo": [{"call": "onBump"}]}
                }}
            },
            "inner-box": {
                "declarations": [],
                "root": {"view": [
                    {"text": [{"input": "title"}, {"literal": ": "}, {"input": "val"}]},
                    {"button": {"title": [{"literal": "+1"}], "actions": [{"call": "onGo"}]}}
                ]}
            }
        }
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    let js = p.emit();
    assert!(js.contains("\"Total: \" + scope[0]"));
    assert!(js.contains("set0(scope, (scope[0] + 1));"));

    // Cyclic component call must be rejected.
    let cyclic = json!({
        "version": 5,
        "declarations": [],
        "root": {"instance": {"tag": "a-b", "props": {"x": {"number": 1}}}},
        "modules": {"a-b": {"declarations": [], "root": {"instance": {"tag": "a-b", "props": {"x": {"number": 2}}}}}}
    });
    let err = crate::official::decode(&cyclic.to_string()).unwrap_err();
    assert!(err.contains("cyclic component"), "{err}");
}

#[test]
fn v14_rejects_missing_props_callbacks_const_writes_and_invalid_else() {
    use serde_json::json;
    let compile =
        |doc: serde_json::Value| crate::official::decode(&doc.to_string()).and_then(lower);
    for (doc, expected) in [
        (
            json!({
                "version": 5, "declarations": [],
                "root": {"view": [{"instance": {"tag": "c-c"}}]},
                "modules": {"c-c": {"declarations": [], "root": {"text": [{"input": "missing"}]}}}
            }),
            "missing input.missing",
        ),
        (
            json!({
                "version": 5, "declarations": [],
                "root": {"view": [{"instance": {"tag": "c-c"}}]},
                "modules": {"c-c": {"declarations": [], "root": {"button": {"title": [{"literal": "x"}], "actions": [{"call": "onNope"}]}}}}
            }),
            "missing event callback input.onNope",
        ),
        (
            json!({
                "version": 5, "declarations": [{"kind": "let", "name": "xs", "init": {"array": [{"number": 1}]}}],
                "root": {"view": [{"for": {"params": ["x"], "source": {"read": "xs"}, "body": [
                    {"instance": {"tag": "c-c", "props": {"x": {"read": "x"}}}}
                ]}}]},
                "modules": {"c-c": {
                    "declarations": [{"kind": "const", "name": "c", "init": {"read": "x"}}],
                    "root": {"button": {"title": [{"literal": "x"}], "actions": [{"target": "c", "value": {"number": 2}}]}}
                }}
            }),
            "unknown binding `x`",
        ),
        (
            json!({
                "version": 5, "declarations": [{"kind": "let", "name": "xs", "init": {"array": [{"number": 1}]}}],
                "root": {"view": [{"for": {"params": ["x"], "source": {"read": "xs"}, "body": [
                    {"instance": {"tag": "c-c", "props": {"x": {"read": "x"}}}}
                ]}}]},
                "modules": {"c-c": {
                    "declarations": [{"kind": "const", "name": "c", "init": {"input": ["x"]}}],
                    "root": {"button": {"title": [{"literal": "x"}], "actions": [{"target": "c", "value": {"number": 2}}]}}
                }}
            }),
            "read-only const",
        ),
        (
            json!({
                "version": 5, "declarations": [{"kind": "let", "name": "a", "init": {"bool": true}}],
                "root": {"view": [{"if": {"test": {"read": "a"}, "body": [{"text": [{"literal": "A"}]}], "branches": [
                    {"body": [{"text": [{"literal": "B"}]}]},
                    {"test": {"read": "a"}, "body": [{"text": [{"literal": "C"}]}]}
                ]}}]}
            }),
            "<else> must be the last branch",
        ),
        (
            json!({
                "version": 4, "declarations": [],
                "root": {"view": [{"instance": {"tag": "c-c", "title": "A", "props": {"x": {"number": 1}}}}]},
                "modules": {"c-c": {"declarations": [], "root": {"text": [{"literal": "ok"}]}}}
            }),
            "props and events require syntax version 5",
        ),
    ] {
        let err = compile(doc).unwrap_err();
        assert!(err.contains(expected), "got `{err}`, expected `{expected}`");
    }
}

#[test]
fn v15_keyed_for_slices_item_index_and_captures_separately() {
    use serde_json::json;
    let doc = json!({
        "version": 5,
        "declarations": [
            {"kind": "let", "name": "items", "init": {"array": []}},
            {"kind": "let", "name": "tax", "init": {"number": 10}}
        ],
        "root": {"view": [
            {"for": {
                "params": ["item", "i"],
                "source": {"read": "items"},
                "by": "id",
                "body": [
                    {"view": [
                        {"text": [{"value": {"read": "i"}}]},
                        {"text": [{"value": {"member": [{"read": "item"}, "name"]}}]},
                        {"text": [{"value": {"add": [{"member": [{"read": "item"}, "price"]}, {"read": "tax"}]}}]}
                    ]}
                ]
            }}
        ]}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    assert!(p.blocks[1].keyed);
    assert_eq!(p.blocks[0].slots, 7); // items (0), tax (1), region (2..6), dirty_slot (6)
    let js = p.emit();
    assert!(js.contains("reconcileKeyed(scope, 2, scope[0], (__k) => (__k).id, create1, update1, drop1, move1, first1, dirty);"));
    // bit 1 = item, bit 2 = index, bit 4 = tax -> possible_bits = 7.
    assert!(js.contains("if (dirty & 2) write1_0(scope);"));
    assert!(js.contains("if (dirty & 1) write1_1(scope);"));
    assert!(js.contains("if (dirty & 5) write1_2(scope);"));
    assert!(js.contains("function move1(scope, parent, before)"));
    assert!(js.contains("function first1(scope) {\n  return scope[3];\n}"));
}

#[test]
fn v15_keyed_for_by_arrow_and_nested_top_level_if() {
    use serde_json::json;
    let doc = json!({
        "version": 5,
        "declarations": [
            {"kind": "let", "name": "items", "init": {"array": []}},
            {"kind": "let", "name": "show", "init": {"bool": true}}
        ],
        "root": {"view": [
            {"for": {
                "params": ["x"],
                "source": {"read": "items"},
                "by": ["x", {"member": [{"local": "x"}, "id"]}],
                "body": [
                    {"if": {
                        "test": {"read": "show"},
                        "body": [{"text": [{"value": {"member": [{"read": "x"}, "name"]}}]}]
                    }}
                ]
            }}
        ]}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    let js = p.emit();
    assert!(js.contains("reconcileKeyed(scope, 2, scope[0], (x) => (x).id, create1, update1, drop1, move1, first1, dirty);"));
    assert!(js.contains("function move2(scope, parent, before)"));
    assert!(js.contains("function first2(scope)"));
    assert!(js.contains("for (const row of scope[5]) move2(row, parent, before);"));
}

#[test]
fn v15_keyed_for_item_only_writer_guards_against_index_change() {
    use serde_json::json;
    let doc = json!({
        "version": 5,
        "declarations": [{"kind": "let", "name": "items", "init": {"array": []}}],
        "root": {"view": [
            {"for": {
                "params": ["item"],
                "source": {"read": "items"},
                "by": "id",
                "body": [{"text": [{"value": {"member": [{"read": "item"}, "name"]}}]}]
            }}
        ]}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    let js = p.emit();
    assert!(js.contains("function update1(scope, dirty) {\n  if (dirty & 1) write1_0(scope);\n}"));
}

#[test]
fn v15_keyed_for_rejects_v4_and_invalid_key_local() {
    use serde_json::json;
    let compile =
        |doc: serde_json::Value| crate::official::decode(&doc.to_string()).and_then(lower);
    let err_v4 = compile(json!({
        "version": 4,
        "declarations": [{"kind": "let", "name": "items", "init": {"array": []}}],
        "root": {"view": [{"for": {"params": ["x"], "source": {"read": "items"}, "by": "id", "body": [{"text": [{"literal": "a"}]}]}}]}
    }))
    .unwrap_err();
    assert!(err_v4.contains("requires syntax version 5"), "{err_v4}");

    let err_local = compile(json!({
        "version": 5,
        "declarations": [{"kind": "let", "name": "items", "init": {"array": []}}],
        "root": {"view": [{"for": {"params": ["x"], "source": {"read": "items"}, "by": ["a", {"local": "b"}], "body": [{"text": [{"literal": "a"}]}]}}]}
    }))
    .unwrap_err();
    assert!(err_local.contains("not bound here"), "{err_local}");
}

#[test]
fn v16_range_map_filter_and_ternary_track_outer_reads_and_nested_locals() {
    use serde_json::json;
    let doc = json!({
        "version": 5,
        "declarations": [
            {"kind": "let", "name": "n", "init": {"number": 5}},
            {"kind": "let", "name": "offset", "init": {"number": 10}},
            {"kind": "let", "name": "onlyHigh", "init": {"bool": false}},
            {"kind": "let", "name": "limit", "init": {"number": 12}},
            {"kind": "let", "name": "items", "init": {"map": [
                {"range": {"read": "n"}},
                "id",
                {"object": [
                    {"key": "id", "value": {"local": "id"}},
                    {"key": "v", "value": {"add": [{"local": "id"}, {"read": "offset"}]}}
                ]}
            ]}},
            {"kind": "const", "name": "visible", "init": {"cond": [
                {"read": "onlyHigh"},
                {"filter": [{"read": "items"}, "x", {"ge": [{"member": [{"local": "x"}, "v"]}, {"read": "limit"}]}]},
                {"read": "items"}
            ]}},
            {"kind": "const", "name": "nestedSum", "init": {"sum": [
                {"map": [{"read": "visible"}, "r", {"mul": [{"member": [{"local": "r"}, "v"]}, {"number": 2}]}]},
                "y",
                {"local": "y"}
            ]}}
        ],
        "root": {"text": [{"value": {"read": "nestedSum"}}]}
    });
    let p = lower(crate::official::decode(&doc.to_string()).unwrap()).unwrap();
    // `visible` reads items (4), onlyHigh (2), limit (3). `offset` (1) is snapshot-only in `items` init.
    assert_eq!(
        p.bindings[5].derived_from,
        Some([root(2), root(3), root(4)].into())
    );
    let js = p.emit();
    assert!(js.contains("Array.from({ length: scope[0] }, (_, __i) => __i)"));
    assert!(js.contains(".map((id) => ({id: id, v: (id + scope[1])}))"));
    assert!(
        js.contains(
            "((scope[2]) ? ((scope[4]).filter((x) => (((x).v >= scope[3])))) : (scope[4]))"
        )
    );
    assert!(
        js.contains("((scope[5]).map((r) => (((r).v * 2)))).reduce((__acc, y) => __acc + (y), 0)")
    );
}

#[test]
fn v16_rejects_v5_collection_exprs_in_v4_and_unbound_locals() {
    use serde_json::json;
    let compile =
        |doc: serde_json::Value| crate::official::decode(&doc.to_string()).and_then(lower);
    for expr in [
        json!({"range": {"number": 3}}),
        json!({"cond": [{"bool": true}, {"number": 1}, {"number": 2}]}),
        json!({"map": [{"array": []}, "x", {"local": "x"}]}),
        json!({"filter": [{"array": []}, "x", {"bool": true}]}),
    ] {
        let err = compile(json!({
            "version": 4,
            "declarations": [],
            "root": {"text": [{"value": expr}]}
        }))
        .unwrap_err();
        assert!(err.contains("requires syntax version 5"), "{err}");
    }

    let err_local = compile(json!({
        "version": 5,
        "declarations": [],
        "root": {"text": [{"value": {"map": [{"array": []}, "x", {"local": "y"}]}}]}
    }))
    .unwrap_err();
    assert!(err_local.contains("not bound here"), "{err_local}");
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
