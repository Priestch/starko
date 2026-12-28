//! Decode the versioned syntax subset, not Babel internals or executable source.
use crate::Result;
use crate::parser::{Action as ParserAction, Assignment, Declaration, Expr, Node, Template};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

mod instantiate;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    declarations: Vec<Decl>,
    root: Host,
    modules: Option<BTreeMap<String, Module>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Module {
    declarations: Vec<Decl>,
    root: Host,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Argument {
    Read(String),  // caller's lexical binding
    Input(String), // current component's input field
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decl {
    kind: Kind,
    name: String,
    init: Expression,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Let,
    Const,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Expression {
    Read(String),
    Number(u32),
    Add(Box<Self>, Box<Self>),
    Sub(Box<Self>, Box<Self>),
    Mul(Box<Self>, Box<Self>),
    // v4: operators are closed variants, not untrusted JS fragments.
    Rem(Box<Self>, Box<Self>),
    Eq(Box<Self>, Box<Self>),
    Ne(Box<Self>, Box<Self>),
    Lt(Box<Self>, Box<Self>),
    Le(Box<Self>, Box<Self>),
    Gt(Box<Self>, Box<Self>),
    Ge(Box<Self>, Box<Self>),
    Increment(String),
    Bool(bool),
    String(String),
    Array(Vec<Self>),
    Spread(Box<Self>),
    Not(Box<Self>),
    Length(Box<Self>),
    Slice(Box<Self>, Box<Self>, Box<Self>),
    // v4: property chains, indexing, object literals and aggregation.
    Member(Box<Self>, String),
    Index(Box<Self>, Box<Self>),
    Object(Vec<Field>),
    Sum(Box<Self>, String, Box<Self>),
    Cond(Box<Self>, Box<Self>, Box<Self>),
    Range(Box<Self>),
    Map(Box<Self>, String, Box<Self>),
    Filter(Box<Self>, String, Box<Self>),
    Local(String),      // a Sum/Map/Filter/KeyBy parameter read
    Input(Vec<String>), // input.a.b, resolved at the call site
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Field {
    Spread { spread: Box<Expression> },
    Key { key: String, value: Expression },
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Part {
    Literal(String),
    Value(Expression),
    Input(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "lowercase")]
enum Host {
    View(Vec<Self>),
    Text(Vec<Part>),
    Button {
        #[serde(default)]
        class: Option<String>,
        title: Label,
        actions: Vec<Action>,
    },
    Call {
        tag: String,
        value: Argument,
    },
    Instance {
        tag: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        item: Option<Expression>,
        #[serde(default)]
        props: Option<BTreeMap<String, Expression>>,
        #[serde(default)]
        events: Option<BTreeMap<String, Vec<Action>>>,
    },
    Styled {
        class: String,
        host: Box<Self>,
    },
    If {
        test: Expression,
        body: Vec<Self>,
        #[serde(default)]
        branches: Option<Vec<Branch>>,
    },
    For {
        params: Vec<String>,
        source: Expression,
        #[serde(default)]
        by: Option<KeyBy>,
        body: Vec<Self>,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum KeyBy {
    Field(String),
    Fn(String, Expression),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Branch {
    #[serde(default)]
    test: Option<Expression>,
    body: Vec<Host>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Label {
    Static(String),
    Parts(Vec<Part>),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Action {
    Assign(AssignAction),
    Call(CallAction),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignAction {
    target: String,
    value: Expression,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CallAction {
    call: String,
}

// Prove the entire chain is a sequence of identity maps ending in one Text.
// A visited set belongs to a call site, not to the module graph: two siblings
// may share every definition, but must never share a binding or a native node.
fn inline_call(modules: &BTreeMap<String, Module>, first: &str, source: String) -> Result<Node> {
    let mut visited = BTreeSet::new();
    let mut tag = first;
    loop {
        if !visited.insert(tag) {
            return Err(format!("cyclic component chain from <{first}> at <{tag}>"));
        }
        let module = modules
            .get(tag)
            .ok_or_else(|| format!("missing component <{tag}>"))?;
        if !module.declarations.is_empty() {
            return Err(format!("<{tag}> has local declarations; cannot flatten"));
        }
        match &module.root {
            Host::Call {
                tag: next,
                value: Argument::Input(field),
            } if field == "value" => {
                tag = next;
            }
            Host::Text(parts) if matches!(parts.as_slice(), [Part::Input(field)] if field == "value") =>
            {
                return Ok(Node::Text(None, vec![Expr::Read(source)]));
            }
            _ => {
                return Err(format!(
                    "<{tag}> must forward input.value unchanged or render it as the sole Text content"
                ));
            }
        }
    }
}

pub fn decode(json: &str) -> Result<Template> {
    let doc: Document = serde_json::from_str(json).map_err(|e| e.to_string())?;
    match (doc.version, &doc.modules) {
        (1, None) | (2 | 3, Some(_)) | (4 | 5, _) => instantiate::expand(&doc),
        (1, Some(_)) => Err("modules require syntax version 2, 3 or 4".into()),
        (2 | 3, None) => Err("component syntax requires a module table".into()),
        _ => Err(format!("unsupported syntax version {}", doc.version)),
    }
}
