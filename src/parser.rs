//! 小语法的递归下降解析器。标签内读标记，Text 内保留空格，${...} 内切换到表达式。
//! 这里只构造语法树，不决定变量存在哪，也不拼接 JS。
use crate::Result;
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Template {
    pub declarations: Vec<Declaration>,
    pub root: Node,
}

#[derive(Debug)]
pub struct Declaration {
    pub name: String,
    pub init: Expr,
    pub derived: bool,
}

#[derive(Clone, Debug)]
pub enum Action {
    Assign(Assignment),
    Call(String),
}

#[derive(Debug)]
pub enum Node {
    View(Option<String>, Vec<Node>),
    Text(Option<String>, Vec<Expr>),
    Button(Option<String>, Vec<Expr>, Vec<Action>),
    If(Expr, Vec<Node>),
    Switch(Vec<(Option<Expr>, Vec<Node>)>),
    For {
        params: Vec<String>,
        source: Expr,
        by: Option<(String, Expr)>,
        body: Vec<Node>,
    },
    // A dynamic component instance: private declarations plus its root host,
    // bound to the enclosing block's per-row scope by ir::lower.
    Component {
        decls: Vec<Declaration>,
        // (slot name, caller expression): per-row input props.
        inputs: Vec<(String, Expr)>,
        // (event name, actions bound in caller environment): inlined callbacks.
        events: BTreeMap<String, Vec<Action>>,
        body: Box<Node>,
    },
}

#[derive(Clone, Debug)]
pub struct Assignment {
    pub target: String,
    pub value: Expr,
}

// 同一表达式结构：语法树读名字，语义分析读 BindingId，后端读 Slot。
#[derive(Clone, Debug, PartialEq)]
pub enum Expr<V = String> {
    Read(V),
    String(String),
    Number(u32),
    Bool(bool),
    Array(Vec<Self>),
    Spread(Box<Self>),
    Not(Box<Self>),
    Increment(Box<Self>), // The new numeric value, without mutating the operand.
    Binary(&'static str, Box<Self>, Box<Self>),
    Length(Box<Self>),
    Slice(Box<Self>, Box<Self>, Box<Self>),
    // v4 data shapes: property chains, indexing, object literals, aggregation.
    Member(Box<Self>, String),
    Index(Box<Self>, Box<Self>),
    Object(Vec<(Option<String>, Self)>), // None key = spread element
    Sum(Box<Self>, String, Box<Self>),   // sum(array, param => body)
    Cond(Box<Self>, Box<Self>, Box<Self>),
    Range(Box<Self>),
    Map(Box<Self>, String, Box<Self>),
    Filter(Box<Self>, String, Box<Self>),
    Local(String), // A lambda parameter read; substitution must not touch it.
}

impl<V> Expr<V> {
    // A reference can become either another read or a whole expression.
    pub fn try_substitute<W>(self, map: &mut impl FnMut(V) -> Result<Expr<W>>) -> Result<Expr<W>> {
        use Expr::*;
        let mut sub = |e: Box<Self>| e.try_substitute(map).map(Box::new);
        Ok(match self {
            Read(v) => map(v)?,
            Local(name) => Local(name), // bound inside the Sum, not here
            String(s) => String(s),
            Number(n) => Number(n),
            Bool(b) => Bool(b),
            Array(items) => Array(
                items
                    .into_iter()
                    .map(|e| e.try_substitute(map))
                    .collect::<Result<_>>()?,
            ),
            Spread(x) => Spread(sub(x)?),
            Not(x) => Not(sub(x)?),
            Increment(x) => Increment(sub(x)?),
            Binary(op, l, r) => Binary(op, sub(l)?, sub(r)?),
            Length(x) => Length(sub(x)?),
            Slice(x, a, b) => Slice(sub(x)?, sub(a)?, sub(b)?),
            Member(x, name) => Member(sub(x)?, name),
            Index(x, i) => Index(sub(x)?, sub(i)?),
            Object(fields) => Object(
                fields
                    .into_iter()
                    .map(|(k, v)| v.try_substitute(map).map(|v| (k, v)))
                    .collect::<Result<_>>()?,
            ),
            Sum(a, p, b) => Sum(sub(a)?, p, sub(b)?),
            Cond(c, t, f) => Cond(sub(c)?, sub(t)?, sub(f)?),
            Range(n) => Range(sub(n)?),
            Map(a, p, b) => Map(sub(a)?, p, sub(b)?),
            Filter(a, p, b) => Filter(sub(a)?, p, sub(b)?),
        })
    }
}

pub fn parse(source: &str) -> Result<Template> {
    let mut parser = Parser { rest: source };
    parser.template().map_err(|error| {
        let prefix = &source[..source.len() - parser.rest.len()];
        let line = prefix.matches('\n').count() + 1;
        let col = prefix.rsplit('\n').next().unwrap().chars().count() + 1;
        format!("{line}:{col}: {error}")
    })
}

struct Parser<'a> {
    rest: &'a str,
}

impl Parser<'_> {
    fn take(&mut self, token: &str) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &str) -> Result<()> {
        if self.take(token) {
            Ok(())
        } else {
            Err(format!("expected {token:?}"))
        }
    }

    fn ident(&mut self) -> Result<String> {
        self.rest = self.rest.trim_start();
        let len = self
            .rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if len == 0 || self.rest.as_bytes()[0].is_ascii_digit() {
            return Err("expected identifier".into());
        }
        let name = self.rest[..len].to_owned();
        if matches!(name.as_str(), "true" | "false") {
            return Err("reserved literal".into());
        }
        self.rest = &self.rest[len..];
        Ok(name)
    }

    fn string(&mut self) -> Result<String> {
        self.expect("\"")?;
        let (value, rest) = self.rest.split_once('"').ok_or("unterminated string")?;
        if value.contains('\\') {
            return Err("escapes in string literals are not supported".into());
        }
        self.rest = rest;
        Ok(value.into())
    }

    fn number<T: std::str::FromStr>(&mut self) -> Result<T> {
        self.rest = self.rest.trim_start();
        let len = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        let value = self.rest[..len]
            .parse()
            .map_err(|_| "expected integer in range")?;
        self.rest = &self.rest[len..];
        Ok(value)
    }

    // 优先级爬升：右操作数只吃掉绑定得更紧的运算符，因而 a+b===c 是 (a+b)===c。
    fn expr(&mut self, min: u8) -> Result<Expr> {
        let mut left = self.atom()?;
        loop {
            let ops = [
                ("===", 1),
                ("!==", 1),
                (">=", 2),
                ("<=", 2),
                (">", 2),
                ("<", 2),
                ("+", 3),
                ("-", 3),
                ("*", 4),
                ("%", 4),
            ];
            let Some((op, prec)) = ops
                .into_iter()
                .find(|(op, prec)| *prec >= min && self.take(op))
            else {
                break;
            };
            left = Expr::Binary(op, Box::new(left), Box::new(self.expr(prec + 1)?));
        }
        Ok(left)
    }

    // 属性值只读一个原子，避免把标签结尾的 > 当成比较符；复合表达式用括号。
    fn atom(&mut self) -> Result<Expr> {
        self.rest = self.rest.trim_start();
        let mut value = if self.take("(") {
            let value = self.expr(0)?;
            self.expect(")")?;
            value
        } else if self.take("[") {
            let mut items = vec![];
            while !self.take("]") {
                let spread = self.take("...");
                let item = self.expr(0)?;
                items.push(if spread {
                    Expr::Spread(Box::new(item))
                } else {
                    item
                });
                if !self.take(",") {
                    self.expect("]")?;
                    break;
                }
            }
            Expr::Array(items)
        } else if self.take("!") {
            Expr::Not(Box::new(self.atom()?))
        } else if self.take("-") {
            // No negative literals in the grammar: desugar -x as 0 - x.
            Expr::Binary("-", Box::new(Expr::Number(0)), Box::new(self.atom()?))
        } else if self.rest.starts_with('"') {
            Expr::String(self.string()?)
        } else if self.rest.starts_with(|c: char| c.is_ascii_digit()) {
            Expr::Number(self.number()?)
        } else if self.rest.starts_with("true") && !self.rest[4..].starts_with(is_word) {
            self.take("true");
            Expr::Bool(true)
        } else if self.rest.starts_with("false") && !self.rest[5..].starts_with(is_word) {
            self.take("false");
            Expr::Bool(false)
        } else {
            Expr::Read(self.ident()?)
        };
        while self.take(".") {
            value = match self.ident()?.as_str() {
                "length" => Expr::Length(Box::new(value)),
                "slice" => {
                    self.expect("(")?;
                    let start = self.expr(0)?;
                    self.expect(",")?;
                    let end = self.expr(0)?;
                    self.expect(")")?;
                    Expr::Slice(Box::new(value), Box::new(start), Box::new(end))
                }
                _ => return Err("only .length and .slice(start, end) are supported".into()),
            };
        }
        Ok(value)
    }

    fn template(&mut self) -> Result<Template> {
        let mut declarations = vec![];
        while self.take("<let/") {
            let name = self.ident()?;
            self.expect("=")?;
            declarations.push(Declaration {
                name,
                init: self.atom()?,
                derived: false,
            });
            self.expect(">")?;
        }
        let root = self.node()?;
        if matches!(root, Node::If(..) | Node::For { .. }) || !self.rest.trim().is_empty() {
            return Err("expected one host root".into());
        }
        Ok(Template { declarations, root })
    }

    fn node(&mut self) -> Result<Node> {
        self.expect("<")?;
        let tag = self.ident()?;
        match tag.as_str() {
            "View" | "Text" => {
                let class = if self.take("class") {
                    self.expect("=")?;
                    Some(self.string()?)
                } else {
                    None
                };
                self.expect(">")?;
                if tag == "Text" {
                    Ok(Node::Text(class, self.text()?))
                } else {
                    Ok(Node::View(class, self.children(&tag)?))
                }
            }
            "Button" => {
                let class = if self.take("class") {
                    self.expect("=")?;
                    Some(self.string()?)
                } else {
                    None
                };
                self.expect("title")?;
                self.expect("=")?;
                let title = self.atom()?;
                self.expect("onPress()")?;
                self.expect("{")?;
                let mut actions = vec![];
                while !self.take("}") {
                    let target = self.ident()?;
                    let value = if self.take("++") {
                        Expr::Increment(Box::new(Expr::Read(target.clone())))
                    } else {
                        self.expect("=")?;
                        self.expr(0)?
                    };
                    actions.push(Action::Assign(Assignment { target, value }));
                    if !self.take(";") {
                        self.expect("}")?;
                        break;
                    }
                }
                self.expect("/>")?;
                Ok(Node::Button(class, vec![title], actions))
            }
            "if" => {
                self.expect("(")?;
                let test = self.expr(0)?;
                self.expect(")")?;
                self.expect(">")?;
                Ok(Node::If(test, self.children(&tag)?))
            }
            "for" => {
                self.expect("|")?;
                let mut params = vec![self.ident()?];
                if self.take(",") {
                    params.push(self.ident()?);
                }
                self.expect("|")?;
                self.expect("of")?;
                self.expect("=")?;
                let array = self.atom()?;
                self.expect(">")?;
                Ok(Node::For {
                    params,
                    source: array,
                    by: None,
                    body: self.children(&tag)?,
                })
            }
            _ => Err(format!("unsupported tag <{tag}>")),
        }
    }

    fn children(&mut self, tag: &str) -> Result<Vec<Node>> {
        let mut nodes = vec![];
        while !self.take("</") {
            nodes.push(self.node()?);
        }
        self.expect(tag)?;
        self.expect(">")?;
        Ok(nodes)
    }

    fn text(&mut self) -> Result<Vec<Expr>> {
        let mut parts = vec![];
        loop {
            if let Some(rest) = self.rest.strip_prefix("</Text>") {
                self.rest = rest;
                return Ok(parts);
            }
            if let Some(rest) = self.rest.strip_prefix("${") {
                self.rest = rest;
                parts.push(self.expr(0)?);
                self.expect("}")?;
            } else {
                let end = [self.rest.find('<'), self.rest.find("${")]
                    .into_iter()
                    .flatten()
                    .min()
                    .ok_or("missing </Text>")?;
                if end == 0 {
                    return Err("nested markup inside Text is unsupported".into());
                }
                parts.push(Expr::String(self.rest[..end].into()));
                self.rest = &self.rest[end..];
            }
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
