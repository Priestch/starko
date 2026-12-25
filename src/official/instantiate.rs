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
struct Lexical<'a> {
    title: Option<&'a str>,
    // The slot name a dynamic input.item resolves to inside this component.
    input_name: Option<String>,
    version: u32,
    dynamic: bool,
    names: BTreeMap<String, String>,
}

impl Lexical<'_> {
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
        self.expr_scoped(n, false)
    }

    fn expr_scoped(&self, n: &Expression, in_sum: bool) -> Result<Expr> {
        use Expression::*;
        let sub = |n| self.expr_scoped(n, in_sum).map(Box::new);
        let plain = |n| self.expr_scoped(n, in_sum);
        Ok(match n {
            Read(name) => Expr::Read(self.resolve(name)?),
            Number(n) => Expr::Number(*n),
            Add(l, r) => Expr::Binary("+", sub(l)?, sub(r)?),
            Sub(l, r) => Expr::Binary("-", sub(l)?, sub(r)?),
            Mul(l, r) => Expr::Binary("*", sub(l)?, sub(r)?),
            Local(name) if in_sum => Expr::Local(name.clone()),
            Local(name) => return Err(format!("`{name}` is not bound here")),
            Input(chain) => {
                if chain.len() == 1 && chain[0] == "title" {
                    return Ok(Expr::String(
                        self.title.ok_or("no input.title at root")?.into(),
                    ));
                }
                if chain.first().map(|s| s.as_str()) == Some("item") {
                    let name = self
                        .input_name
                        .as_ref()
                        .ok_or("input.item requires an item call site")?;
                    let mut e = Expr::Read(name.clone());
                    for field in &chain[1..] {
                        e = Expr::Member(Box::new(e), field.clone());
                    }
                    return Ok(e);
                }
                return Err(format!("unsupported input.{}", chain.join(".")));
            }
            _ if self.version != 4 => return Err("expression requires syntax version 4".into()),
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
                        other => self.expr_scoped(other, in_sum),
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
            Sum(a, p, b) => Expr::Sum(sub(a)?, p.clone(), Box::new(self.expr_scoped(b, true)?)),
        })
    }

    // Fold adjacent literals after replacing input.title. This also produces
    // the same Text writer as a handwritten flat template.
    fn parts(&self, parts: &[Part]) -> Result<Vec<Expr>> {
        let mut out = Vec::new();
        for part in parts {
            let text = match part {
                Part::Value(n) => {
                    out.push(self.expr(n)?);
                    continue;
                }
                Part::Literal(s) => s.as_str(),
                Part::Input(field) if field == "title" => {
                    self.title.ok_or("no input.title at root")?
                }
                Part::Input(field) if field == "item" => {
                    // The input becomes a per-row slot read; ir binds the slot.
                    let name = self
                        .input_name
                        .as_deref()
                        .ok_or("input.item requires an item call site")?;
                    out.push(Expr::Read(name.into()));
                    continue;
                }
                Part::Input(field) => return Err(format!("unsupported input.{field}")),
            };
            if let Some(Expr::String(prev)) = out.last_mut() {
                prev.push_str(text);
            } else {
                out.push(Expr::String(text.into()));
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
            Host::Instance { tag, title, item } => {
                if !matches!(doc.version, 3 | 4) {
                    return Err("static instances require syntax version 3 or 4".into());
                }
                match (title, item) {
                    (Some(_), None) | (None, Some(_)) => {}
                    _ => {
                        return Err(format!("<{tag}>: expected a static title or an item prop"));
                    }
                }
                if !env.dynamic && env.title.is_some() {
                    return Err("static instances require a fixed root call site".into());
                }
                if !env.dynamic && item.is_some() {
                    return Err("input props require a dynamic call site".into());
                }
                let module = doc
                    .modules
                    .as_ref()
                    .and_then(|m| m.get(tag))
                    .ok_or_else(|| format!("missing component <{tag}>"))?;
                if env.dynamic {
                    // Same definition, other strategy: the instance's state is
                    // allocated in the region's row scope by ir::lower, not in
                    // the root. Keep module-local names; the env stays private.
                    let mut input = None;
                    let mut input_name = None;
                    if let Some(caller) = item {
                        let mut name = "__input".to_string();
                        while module.declarations.iter().any(|d| d.name == name) {
                            name.push('_');
                        }
                        // The prop expression resolves in the CALLER's env.
                        input = Some((name.clone(), env.expr(caller)?));
                        input_name = Some(name);
                    }
                    let mut child = Lexical {
                        title: title.as_deref(),
                        input_name,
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
                        input,
                        body: Box::new(body),
                    });
                }
                let Some(title) = title else {
                    return Err("<{tag}>: a fixed call site needs a static title".into());
                };
                let id = self.next_instance;
                self.next_instance += 1;
                // Never inherit the caller's names. Bind only this module's declarations.
                let mut child = Lexical {
                    title: Some(title.as_str()),
                    version: doc.version,
                    ..Lexical::default()
                };
                self.declare(&mut child, &module.declarations, Some(id))
                    .and_then(|()| self.node(doc, &module.root, &child))
                    .map_err(|e| format!("<{tag}> instance {id}: {e}"))?
            }
            Host::Call { tag, value } => {
                if !matches!(doc.version, 2 | 4) || env.dynamic {
                    return Err(
                        "forwarding calls require syntax version 2 or 4 and a fixed lifetime"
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
                if doc.version != 4 && class.is_some() {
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
                let actions = actions
                    .iter()
                    .map(|a| {
                        Ok(Assignment {
                            target: env.resolve(&a.target)?,
                            value: match &a.value {
                                Expression::Increment(name)
                                    if doc.version == 4 && name == &a.target =>
                                {
                                    Expr::Increment(Box::new(Expr::Read(env.resolve(name)?)))
                                }
                                value => env.expr(value)?,
                            },
                        })
                    })
                    .collect::<Result<_>>()?;
                Node::Button(class.clone(), title, actions)
            }
            _ if doc.version != 4 => return Err("host requires syntax version 4".into()),
            Host::Styled { class, host } => match host.as_ref() {
                Host::View(children) => {
                    Node::View(Some(class.clone()), self.children(doc, children, env)?)
                }
                Host::Text(parts) => Node::Text(Some(class.clone()), env.parts(parts)?),
                _ => return Err("class requires View or Text".into()),
            },
            Host::If { test, body } => {
                if body.is_empty() {
                    return Err("empty if body".into());
                }
                let child = Lexical {
                    dynamic: true,
                    ..env.clone()
                };
                Node::If(env.expr(test)?, self.children(doc, body, &child)?)
            }
            Host::For {
                params,
                source,
                body,
            } => {
                if !(1..=2).contains(&params.len()) || body.is_empty() {
                    return Err("for requires item, optional index and a body".into());
                }
                // Resolve `of` in the caller before shadowing any name in the body.
                let source = env.expr(source)?;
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
                Node::For(locals, source, self.children(doc, body, &child)?)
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
    if matches!(root, Node::If(..) | Node::For(..)) {
        return Err("a region requires a host root".into());
    }
    Ok(Template {
        declarations: expansion.declarations,
        root,
    })
}
