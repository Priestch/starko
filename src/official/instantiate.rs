//! Expand fixed-lifetime calls before IR allocation. A component's lexical
//! environment is private even though its physical storage belongs to the root.
use super::*;

fn validate_name(name: &str) -> Result<()> {
    // Names also appear in generated single-line comments.
    if name.is_empty()
        || name.starts_with(|c: char| c.is_ascii_digit())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$'))
    {
        return Err(format!("invalid declaration name {name:?}"));
    }
    Ok(())
}

#[derive(Clone, Default)]
struct Lexical {
    in_instance: bool,
    static_props: BTreeMap<String, Expr>,
    dynamic_props: BTreeMap<String, String>,
    static_events: BTreeMap<String, Vec<ParserAction>>,
    dynamic_events: BTreeSet<String>,
    version: u32,
    dynamic: bool,
    names: BTreeMap<String, String>,
    call_stack: BTreeSet<String>,
}

impl Lexical {
    fn resolve(&self, name: &str) -> Result<String> {
        // v1/v2 have no instance locals; defer binding checks to ir::lower.
        if self.version < 3 {
            return Ok(name.into());
        }
        self.names
            .get(name)
            .cloned()
            .ok_or_else(|| format!("unknown binding `{name}`"))
    }

    fn expr(&self, n: &Expression) -> Result<Expr> {
        self.expr_scoped(n, &[])
    }

    fn expr_scoped(&self, n: &Expression, locals: &[&str]) -> Result<Expr> {
        use Expression::*;
        let sub = |n| self.expr_scoped(n, locals).map(Box::new);
        let plain = |n| self.expr_scoped(n, locals);
        Ok(match n {
            Read(name) => Expr::Read(self.resolve(name)?),
            Number(n) => Expr::Number(*n),
            Add(l, r) => Expr::Binary("+", sub(l)?, sub(r)?),
            Sub(l, r) => Expr::Binary("-", sub(l)?, sub(r)?),
            Mul(l, r) => Expr::Binary("*", sub(l)?, sub(r)?),
            Local(name) if locals.contains(&name.as_str()) => Expr::Local(name.clone()),
            Local(name) => return Err(format!("`{name}` is not bound here")),
            Input(chain) => {
                if self.version < 5 {
                    if chain.len() == 1 && chain[0] == "title" {
                        return self
                            .static_props
                            .get("title")
                            .cloned()
                            .ok_or_else(|| "no input.title at root".into());
                    }
                    if chain.first().map(|s| s.as_str()) == Some("item") {
                        let name = self
                            .dynamic_props
                            .get("item")
                            .ok_or("input.item requires an item call site")?;
                        let mut e = Expr::Read(name.clone());
                        for field in &chain[1..] {
                            e = Expr::Member(Box::new(e), field.clone());
                        }
                        return Ok(e);
                    }
                    return Err(format!("unsupported input.{}", chain.join(".")));
                }
                let key = &chain[0];
                let mut e = if let Some(val) = self.static_props.get(key) {
                    val.clone()
                } else if let Some(name) = self.dynamic_props.get(key) {
                    Expr::Read(name.clone())
                } else {
                    return Err(format!("missing input.{key}"));
                };
                for field in &chain[1..] {
                    e = Expr::Member(Box::new(e), field.clone());
                }
                return Ok(e);
            }
            _ if self.version < 4 => return Err("expression requires syntax version 4".into()),
            Rem(l, r) => Expr::Binary("%", sub(l)?, sub(r)?),
            Eq(l, r) => Expr::Binary("===", sub(l)?, sub(r)?),
            Ne(l, r) => Expr::Binary("!==", sub(l)?, sub(r)?),
            Lt(l, r) => Expr::Binary("<", sub(l)?, sub(r)?),
            Le(l, r) => Expr::Binary("<=", sub(l)?, sub(r)?),
            Gt(l, r) => Expr::Binary(">", sub(l)?, sub(r)?),
            Ge(l, r) => Expr::Binary(">=", sub(l)?, sub(r)?),
            Increment(_) => return Err("increment requires a standalone update".into()),
            Bool(b) => Expr::Bool(*b),
            String(s) => Expr::String(s.clone()),
            Array(items) => Expr::Array(
                items
                    .iter()
                    .map(|item| match item {
                        Spread(x) => Ok(Expr::Spread(sub(x)?)),
                        other => self.expr_scoped(other, locals),
                    })
                    .collect::<Result<_>>()?,
            ),
            Spread(_) => return Err("spread requires an array element".into()),
            Not(x) => Expr::Not(sub(x)?),
            Length(x) => Expr::Length(sub(x)?),
            Slice(x, a, b) => Expr::Slice(sub(x)?, sub(a)?, sub(b)?),
            Member(x, name) => Expr::Member(sub(x)?, name.clone()),
            Index(x, i) => Expr::Index(sub(x)?, sub(i)?),
            Object(fields) => Expr::Object(
                fields
                    .iter()
                    .map(|f| match f {
                        Field::Spread { spread } => Ok((None, plain(spread)?)),
                        Field::Key { key, value } => Ok((Some(key.clone()), plain(value)?)),
                    })
                    .collect::<Result<_>>()?,
            ),
            Sum(a, p, b) => {
                validate_name(p)?;
                let mut inner = locals.to_vec();
                inner.push(p.as_str());
                Expr::Sum(sub(a)?, p.clone(), Box::new(self.expr_scoped(b, &inner)?))
            }
            _ if self.version < 5 => return Err("expression requires syntax version 5".into()),
            Cond(c, t, f) => Expr::Cond(sub(c)?, sub(t)?, sub(f)?),
            Range(n) => Expr::Range(sub(n)?),
            Map(a, p, b) => {
                validate_name(p)?;
                let mut inner = locals.to_vec();
                inner.push(p.as_str());
                Expr::Map(sub(a)?, p.clone(), Box::new(self.expr_scoped(b, &inner)?))
            }
            Filter(a, p, b) => {
                validate_name(p)?;
                let mut inner = locals.to_vec();
                inner.push(p.as_str());
                Expr::Filter(sub(a)?, p.clone(), Box::new(self.expr_scoped(b, &inner)?))
            }
        })
    }

    // Fold adjacent literals after replacing input.title. This also produces
    // the same Text writer as a handwritten flat template.
    fn parts(&self, parts: &[Part]) -> Result<Vec<Expr>> {
        let mut out = Vec::new();
        for part in parts {
            let owned;
            let text = match part {
                Part::Value(n) => {
                    out.push(self.expr(n)?);
                    continue;
                }
                Part::Literal(s) => s.as_str(),
                Part::Input(field) if self.version < 5 => {
                    if field == "title" {
                        let Some(Expr::String(s)) = self.static_props.get("title") else {
                            return Err("no input.title at root".into());
                        };
                        s.as_str()
                    } else if field == "item" {
                        // The input becomes a per-row slot read; ir binds the slot.
                        let name = self
                            .dynamic_props
                            .get("item")
                            .ok_or("input.item requires an item call site")?;
                        out.push(Expr::Read(name.into()));
                        continue;
                    } else {
                        return Err(format!("unsupported input.{field}"));
                    }
                }
                Part::Input(field) => {
                    if let Some(val) = self.static_props.get(field) {
                        if let Expr::String(s) = val {
                            owned = s.clone();
                            owned.as_str()
                        } else {
                            out.push(val.clone());
                            continue;
                        }
                    } else if let Some(name) = self.dynamic_props.get(field) {
                        out.push(Expr::Read(name.into()));
                        continue;
                    } else {
                        return Err(format!("missing input.{field}"));
                    }
                }
            };
            if let Some(Expr::String(prev)) = out.last_mut() {
                prev.push_str(text);
            } else {
                out.push(Expr::String(text.into()));
            }
        }
        Ok(out)
    }

    fn resolve_actions(&self, actions: &[Action]) -> Result<Vec<ParserAction>> {
        let mut out = Vec::new();
        for a in actions {
            match a {
                Action::Assign(a) => {
                    let target = self.resolve(&a.target)?;
                    let value = match &a.value {
                        Expression::Increment(name) if self.version >= 4 && name == &a.target => {
                            Expr::Increment(Box::new(Expr::Read(self.resolve(name)?)))
                        }
                        value => self.expr(value)?,
                    };
                    out.push(ParserAction::Assign(Assignment { target, value }));
                }
                Action::Call(c) => {
                    if self.version < 5 {
                        return Err("event callbacks require syntax version 5".into());
                    }
                    if self.dynamic {
                        if !self.dynamic_events.contains(&c.call) {
                            return Err(format!("missing event callback input.{}", c.call));
                        }
                        out.push(ParserAction::Call(c.call.clone()));
                    } else {
                        let resolved = self
                            .static_events
                            .get(&c.call)
                            .ok_or_else(|| format!("missing event callback input.{}", c.call))?;
                        out.extend(resolved.iter().cloned());
                    }
                }
            }
        }
        Ok(out)
    }
}

#[derive(Default)]
struct Expansion {
    declarations: Vec<Declaration>,
    used: BTreeSet<String>,
    next_instance: usize,
}

impl Expansion {
    fn declare(
        &mut self,
        env: &mut Lexical,
        decls: &[Decl],
        instance: Option<usize>,
    ) -> Result<()> {
        for Decl { kind, name, init } in decls {
            validate_name(name)?;
            if env.names.contains_key(name) {
                return Err(format!("duplicate state `{name}`"));
            }
            let init = env.expr(init)?;
            let mut fresh = match instance {
                None => name.clone(),
                Some(id) => format!("local{id}_{name}"),
            };
            while self.used.contains(&fresh) {
                fresh.push('_');
            }
            self.used.insert(fresh.clone());
            env.names.insert(name.clone(), fresh.clone());
            self.declarations.push(Declaration {
                name: fresh,
                init,
                derived: matches!(kind, Kind::Const),
            });
        }
        Ok(())
    }

    fn children(&mut self, doc: &Document, nodes: &[Host], env: &Lexical) -> Result<Vec<Node>> {
        nodes.iter().map(|c| self.node(doc, c, env)).collect()
    }

    fn node(&mut self, doc: &Document, host: &Host, env: &Lexical) -> Result<Node> {
        Ok(match host {
            Host::Instance {
                tag,
                title,
                item,
                props,
                events,
            } => {
                if !matches!(doc.version, 3..=5) {
                    return Err("static instances require syntax version 3, 4 or 5".into());
                }
                let module = doc
                    .modules
                    .as_ref()
                    .and_then(|m| m.get(tag))
                    .ok_or_else(|| format!("missing component <{tag}>"))?;
                if doc.version < 5 {
                    if props.is_some() || events.is_some() {
                        return Err("props and events require syntax version 5".into());
                    }
                    match (title, item) {
                        (Some(_), None) | (None, Some(_)) => {}
                        _ => {
                            return Err(format!(
                                "<{tag}>: expected a static title or an item prop"
                            ));
                        }
                    }
                    if !env.dynamic && env.in_instance {
                        return Err("static instances require a fixed root call site".into());
                    }
                    if !env.dynamic && item.is_some() {
                        return Err("input props require a dynamic call site".into());
                    }
                    if env.dynamic {
                        let mut dynamic_props = BTreeMap::new();
                        let mut static_props = BTreeMap::new();
                        let mut inputs = Vec::new();
                        if let Some(t) = title {
                            static_props.insert("title".into(), Expr::String(t.clone()));
                        }
                        if let Some(caller) = item {
                            let mut name = "__input".to_string();
                            while module.declarations.iter().any(|d| d.name == name) {
                                name.push('_');
                            }
                            inputs.push((name.clone(), env.expr(caller)?));
                            dynamic_props.insert("item".into(), name);
                        }
                        let mut child = Lexical {
                            in_instance: true,
                            static_props,
                            dynamic_props,
                            version: doc.version,
                            dynamic: true,
                            ..Lexical::default()
                        };
                        let mut decls = Vec::new();
                        for Decl { kind, name, init } in &module.declarations {
                            validate_name(name)?;
                            if !matches!(kind, Kind::Let) {
                                return Err(format!(
                                    "<{tag}>: const needs a fixed lifetime; use let inside dynamic components"
                                ));
                            }
                            if child.names.contains_key(name) {
                                return Err(format!("duplicate state `{name}`"));
                            }
                            let init = child.expr(init)?;
                            child.names.insert(name.clone(), name.clone());
                            decls.push(Declaration {
                                name: name.clone(),
                                init,
                                derived: false,
                            });
                        }
                        let body = self
                            .node(doc, &module.root, &child)
                            .map_err(|e| format!("<{tag}> dynamic instance: {e}"))?;
                        return Ok(Node::Component {
                            decls,
                            inputs,
                            events: BTreeMap::new(),
                            body: Box::new(body),
                        });
                    }
                    let Some(title) = title else {
                        return Err("<{tag}>: a fixed call site needs a static title".into());
                    };
                    let id = self.next_instance;
                    self.next_instance += 1;
                    let mut static_props = BTreeMap::new();
                    static_props.insert("title".into(), Expr::String(title.clone()));
                    let mut child = Lexical {
                        in_instance: true,
                        static_props,
                        version: doc.version,
                        ..Lexical::default()
                    };
                    return self
                        .declare(&mut child, &module.declarations, Some(id))
                        .and_then(|()| self.node(doc, &module.root, &child))
                        .map_err(|e| format!("<{tag}> instance {id}: {e}"));
                }

                // v5: multi-props, event callbacks, nested components, dynamic const.
                if env.call_stack.contains(tag) {
                    return Err(format!("cyclic component <{tag}>"));
                }
                let mut child_stack = env.call_stack.clone();
                child_stack.insert(tag.clone());

                let mut raw_props = BTreeMap::new();
                if let Some(t) = title {
                    raw_props.insert("title".into(), Expr::String(t.clone()));
                }
                if let Some(caller) = item {
                    if raw_props.contains_key("item") {
                        return Err(format!("<{tag}>: duplicate prop `item`"));
                    }
                    raw_props.insert("item".into(), env.expr(caller)?);
                }
                if let Some(map) = props {
                    for (k, v) in map {
                        validate_name(k)?;
                        if raw_props.contains_key(k) {
                            return Err(format!("<{tag}>: duplicate prop `{k}`"));
                        }
                        raw_props.insert(k.clone(), env.expr(v)?);
                    }
                }
                let mut resolved_events = BTreeMap::new();
                if let Some(map) = events {
                    for (k, actions) in map {
                        validate_name(k)?;
                        if raw_props.contains_key(k) {
                            return Err(format!("<{tag}>: `{k}` cannot be both prop and event"));
                        }
                        resolved_events.insert(k.clone(), env.resolve_actions(actions)?);
                    }
                }

                if env.dynamic {
                    let mut static_props = BTreeMap::new();
                    let mut dynamic_props = BTreeMap::new();
                    let mut inputs = Vec::new();
                    for (prop_name, val) in raw_props {
                        if matches!(val, Expr::String(_) | Expr::Number(_) | Expr::Bool(_)) {
                            static_props.insert(prop_name, val);
                        } else {
                            let mut slot_name = format!("__input_{prop_name}");
                            while module.declarations.iter().any(|d| d.name == slot_name) {
                                slot_name.push('_');
                            }
                            dynamic_props.insert(prop_name, slot_name.clone());
                            inputs.push((slot_name, val));
                        }
                    }
                    let dynamic_events: BTreeSet<String> =
                        resolved_events.keys().cloned().collect();
                    let mut child = Lexical {
                        in_instance: true,
                        static_props,
                        dynamic_props,
                        dynamic_events,
                        version: doc.version,
                        dynamic: true,
                        call_stack: child_stack,
                        ..Lexical::default()
                    };
                    let mut decls = Vec::new();
                    for Decl { kind, name, init } in &module.declarations {
                        validate_name(name)?;
                        if child.names.contains_key(name) {
                            return Err(format!("duplicate state `{name}`"));
                        }
                        let init = child.expr(init)?;
                        child.names.insert(name.clone(), name.clone());
                        decls.push(Declaration {
                            name: name.clone(),
                            init,
                            derived: matches!(kind, Kind::Const),
                        });
                    }
                    let body = self
                        .node(doc, &module.root, &child)
                        .map_err(|e| format!("<{tag}> dynamic instance: {e}"))?;
                    return Ok(Node::Component {
                        decls,
                        inputs,
                        events: resolved_events,
                        body: Box::new(body),
                    });
                }

                let id = self.next_instance;
                self.next_instance += 1;
                let mut static_props = BTreeMap::new();
                let mut dynamic_props = BTreeMap::new();
                for (prop_name, val) in raw_props {
                    if matches!(val, Expr::String(_) | Expr::Number(_) | Expr::Bool(_)) {
                        static_props.insert(prop_name, val);
                    } else {
                        let mut fresh = format!("local{id}__in_{prop_name}");
                        while self.used.contains(&fresh) {
                            fresh.push('_');
                        }
                        self.used.insert(fresh.clone());
                        self.declarations.push(Declaration {
                            name: fresh.clone(),
                            init: val,
                            derived: true,
                        });
                        dynamic_props.insert(prop_name, fresh);
                    }
                }
                let mut child = Lexical {
                    in_instance: true,
                    static_props,
                    dynamic_props,
                    static_events: resolved_events,
                    version: doc.version,
                    call_stack: child_stack,
                    ..Lexical::default()
                };
                self.declare(&mut child, &module.declarations, Some(id))
                    .and_then(|()| self.node(doc, &module.root, &child))
                    .map_err(|e| format!("<{tag}> instance {id}: {e}"))?
            }
            Host::Call { tag, value } => {
                if !matches!(doc.version, 2 | 4 | 5) || env.dynamic {
                    return Err(
                        "forwarding calls require syntax version 2, 4 or 5 and a fixed lifetime"
                            .into(),
                    );
                }
                let Argument::Read(source) = value else {
                    return Err(format!("<{tag}> requires a root binding, not input"));
                };
                let modules = doc.modules.as_ref().ok_or("missing component table")?;
                inline_call(modules, tag, env.resolve(source)?)?
            }
            Host::View(children) => Node::View(None, self.children(doc, children, env)?),
            Host::Text(parts) => Node::Text(None, env.parts(parts)?),
            Host::Button {
                class,
                title,
                actions,
            } => {
                if doc.version < 4 && class.is_some() {
                    return Err("button class requires syntax version 4".into());
                }
                let title = match title {
                    Label::Static(s) => vec![Expr::String(s.clone())],
                    Label::Parts(parts) if doc.version >= 3 => env.parts(parts)?,
                    _ => return Err("button parts require syntax version 3 or 4".into()),
                };
                if doc.version < 4 && !matches!(title.as_slice(), [Expr::String(_)]) {
                    return Err("expected a static button label".into());
                }
                if title
                    .iter()
                    .all(|v| matches!(v, Expr::String(s) if s.trim().is_empty()))
                {
                    return Err("empty button label".into());
                }
                let actions = env.resolve_actions(actions)?;
                Node::Button(class.clone(), title, actions)
            }
            _ if doc.version < 4 => return Err("host requires syntax version 4".into()),
            Host::Styled { class, host } => match host.as_ref() {
                Host::View(children) => {
                    Node::View(Some(class.clone()), self.children(doc, children, env)?)
                }
                Host::Text(parts) => Node::Text(Some(class.clone()), env.parts(parts)?),
                _ => return Err("class requires View or Text".into()),
            },
            Host::If {
                test,
                body,
                branches,
            } => {
                if body.is_empty() {
                    return Err("empty if body".into());
                }
                let child = Lexical {
                    dynamic: true,
                    ..env.clone()
                };
                if let Some(extra) = branches {
                    if doc.version < 5 {
                        return Err("else/else-if branches require syntax version 5".into());
                    }
                    if extra.is_empty() {
                        return Err("expected nonempty branches".into());
                    }
                    let mut all = vec![(Some(env.expr(test)?), self.children(doc, body, &child)?)];
                    for (idx, b) in extra.iter().enumerate() {
                        if b.body.is_empty() {
                            return Err("empty branch body".into());
                        }
                        if b.test.is_none() && idx + 1 != extra.len() {
                            return Err("<else> must be the last branch".into());
                        }
                        let cond = b.test.as_ref().map(|t| env.expr(t)).transpose()?;
                        all.push((cond, self.children(doc, &b.body, &child)?));
                    }
                    Node::Switch(all)
                } else {
                    Node::If(env.expr(test)?, self.children(doc, body, &child)?)
                }
            }
            Host::For {
                params,
                source,
                by,
                body,
            } => {
                if !(1..=2).contains(&params.len()) || body.is_empty() {
                    return Err("for requires item, optional index and a body".into());
                }
                // Resolve `of` and `by` in the caller before shadowing any name in the body.
                let source = env.expr(source)?;
                let by = match by {
                    None => None,
                    Some(_) if doc.version < 5 => {
                        return Err("keyed <for by=...> requires syntax version 5".into());
                    }
                    Some(KeyBy::Field(field)) => {
                        validate_name(field)?;
                        Some((
                            "__k".into(),
                            Expr::Member(Box::new(Expr::Local("__k".into())), field.clone()),
                        ))
                    }
                    Some(KeyBy::Fn(param, key_expr)) => {
                        validate_name(param)?;
                        Some((param.clone(), env.expr_scoped(key_expr, &[param.as_str()])?))
                    }
                };
                let mut child = Lexical {
                    dynamic: true,
                    ..env.clone()
                };
                if params.len() == 2 && params[0] == params[1] {
                    return Err(format!("duplicate parameter `{}`", params[0]));
                }
                let mut locals = Vec::new();
                for name in params {
                    validate_name(name)?;
                    // A parameter may spell an alpha-renamed component local.
                    let mut fresh = name.clone();
                    while child
                        .names
                        .iter()
                        .any(|(key, value)| key != name && value == &fresh)
                    {
                        fresh.push('_');
                    }
                    child.names.insert(name.clone(), fresh.clone());
                    locals.push(fresh);
                }
                Node::For {
                    params: locals,
                    source,
                    by,
                    body: self.children(doc, body, &child)?,
                }
            }
        })
    }
}

pub(super) fn expand(doc: &Document) -> Result<Template> {
    let mut expansion = Expansion::default();
    let mut root = Lexical {
        version: doc.version,
        ..Lexical::default()
    };
    expansion.declare(&mut root, &doc.declarations, None)?;
    let root = expansion.node(doc, &doc.root, &root)?;
    if matches!(root, Node::If(..) | Node::Switch(..) | Node::For { .. }) {
        return Err("a region requires a host root".into());
    }
    Ok(Template {
        declarations: expansion.declarations,
        root,
    })
}
