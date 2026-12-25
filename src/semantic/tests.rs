use super::*;
use crate::{official, parser};
use Storage::*;

const CHAIN: &str = include_str!("../../experiments/07-semantic-ir/Chain.syntax.json");
const TIMING: &str = include_str!("../../experiments/07-semantic-ir/Timing.syntax.json");

fn plan(json: &str) -> Plan {
    analyze(official::decode(json).unwrap()).unwrap()
}

fn storage(plan: &Plan) -> Vec<Storage> {
    plan.bindings.iter().map(|b| b.storage).collect()
}

#[test]
fn chain_has_four_identities_but_one_state_source() {
    let p = plan(CHAIN);
    assert_eq!(storage(&p), [Stored, Shared, Inline, Inline]);
    assert_eq!(p.bindings[1].kind, Kind::Alias(BindingId(0)));
    assert_eq!(p.bindings[2].init.reads, [BindingId(1)]);
    assert_eq!(p.bindings[3].init.reads, [BindingId(2)]);
    assert_eq!(p.texts[0][0].expr, Expr::Read(BindingId(3)));
    assert!(
        p.bindings
            .iter()
            .all(|b| b.sources == [BindingId(0)].into())
    );
    assert!(p.to_string().contains("Text #0: reads=[#3] sources=[#0]"));
}

#[test]
fn event_read_is_not_a_render_subscription_or_a_recomputation() {
    let p = plan(TIMING);
    assert_eq!(storage(&p), [Stored, Shared, Stored, Stored, Stored]);
    let dump = p.to_string();
    assert!(dump.contains("Event #0: write=#3 reads=[#1] read_from=[#0]"));
    assert!(dump.contains("Event #0: write=#4 reads=[#2] read_from=[#2]"));
    assert!(dump.contains("Text #0: reads=[#0, #3, #4] sources=[#0, #3, #4]"));
}

#[test]
fn alias_chain_forwards_event_retention_to_derived_owner() {
    let p = plan(
        r#"{"version":1,"declarations":[
        {"kind":"let","name":"x","init":{"number":1}},
        {"kind":"const","name":"y","init":{"add":[{"read":"x"},{"number":0}]}},
        {"kind":"const","name":"a","init":{"read":"y"}},
        {"kind":"const","name":"b","init":{"read":"a"}}],
        "root":{"button":{"title":"Copy","actions":[{"target":"x","value":{"read":"b"}}]}}}"#,
    );
    assert_eq!(storage(&p), [Stored, Stored, Shared, Shared]);
    assert_eq!(p.bindings[3].kind, Kind::Alias(BindingId(2)));
    assert_eq!(p.bindings[3].canonical, BindingId(1));
    assert_eq!(p.bindings[3].sources, [BindingId(0)].into());
}

#[test]
fn dead_computations_do_not_count_as_reads_but_repeated_reads_do() {
    let mut json: serde_json::Value = serde_json::from_str(CHAIN).unwrap();
    let parts = &mut json["root"]["view"][0]["text"];
    parts[0]["value"] = serde_json::json!({"read":"count"});
    assert_eq!(
        storage(&plan(&json.to_string())),
        [Stored, Eliminated, Eliminated, Eliminated]
    );
    json["root"]["view"][0]["text"][0]["value"] = serde_json::json!({"read":"b"});
    assert_eq!(
        storage(&plan(&json.to_string())),
        [Stored, Shared, Inline, Eliminated]
    );
    json["root"]["view"][0]["text"][0]["value"] =
        serde_json::json!({"add":[{"read":"b"},{"read":"b"}]});
    let p = plan(&json.to_string());
    assert_eq!(storage(&p), [Stored, Shared, Stored, Eliminated]);
    assert_eq!(p.texts[0][0].reads, [BindingId(2), BindingId(2)]);
    assert_eq!(p.sources(&p.texts[0][0].reads), [BindingId(0)].into());
}

#[test]
fn let_snapshot_does_not_inherit_initializer_sources() {
    let p = analyze(parser::parse("<let/x=1><let/y=x><Text>${y}</Text>").unwrap()).unwrap();
    assert_eq!(p.bindings[1].kind, Kind::State);
    assert_eq!(p.bindings[1].init.reads, [BindingId(0)]);
    assert_eq!(p.bindings[1].sources, [BindingId(1)].into());
    assert_eq!(storage(&p), [Stored, Stored]);
}

#[test]
fn existing_batch_and_static_instances_keep_separate_sources() {
    let batch = plan(include_str!(
        "../../experiments/04-official-ast-nsh/Batch.syntax.json"
    ));
    assert_eq!(
        batch.bindings[4].sources,
        [BindingId(0), BindingId(1)].into()
    );
    assert_eq!(batch.bindings[3].storage, Stored);
    assert_eq!(batch.handlers[0].len(), 4);
    let shadow = plan(include_str!(
        "../../experiments/06-static-state/Shadow.syntax.json"
    ));
    for i in 0..3 {
        assert_eq!(shadow.texts[i][0].reads, [BindingId(i)]);
        assert_eq!(shadow.handlers[i][0].target, BindingId(i));
    }
}

#[test]
fn validate_before_pruning_and_before_resolving_write_aliases() {
    let mut json: serde_json::Value = serde_json::from_str(CHAIN).unwrap();
    for target in ["a", "b"] {
        json["root"]["view"][1]["button"]["actions"][0]["target"] = target.into();
        let err = analyze(official::decode(&json.to_string()).unwrap()).unwrap_err();
        assert_eq!(err, format!("read-only const `{target}`"));
    }
    for (name, expected) in [
        ("x", "unknown binding"),
        ("a", "unknown binding"),
        ("b", "unknown binding"),
    ] {
        let doc = serde_json::json!({"version":1,"declarations":[
            {"kind":"const","name":"a","init":{"read":name}},
            {"kind":"let","name":"b","init":{"number":0}}],"root":{"view":[]}});
        assert!(
            analyze(official::decode(&doc.to_string()).unwrap())
                .unwrap_err()
                .contains(expected)
        );
    }
    for (src, error) in [
        ("<let/a=1><let/a=2><View></View>", "duplicate state"),
        ("<View><if(true)></if></View>", "static section"),
        ("<View><for|x| of=[1]></for></View>", "static section"),
        ("<let/x=[1]><Text>unused</Text>", "numeric"),
    ] {
        assert!(
            analyze(parser::parse(src).unwrap())
                .unwrap_err()
                .contains(error)
        );
    }
}
