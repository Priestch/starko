import { createParser, TagType } from "htmljs-parser";
import { parse } from "acorn";

const js = code => parse(code, { ecmaVersion: 2023, sourceType: "module" }).body;
export function expression(code) {
  const body = js(`(${code})`);
  if (body.length !== 1) throw new SyntaxError(`Expected expression: ${code}`);
  return body[0].expression;
}

export function identifier(name) {
  const node = name && expression(name);
  if (node?.type !== "Identifier" || node.name !== name) throw new SyntaxError(`Invalid binding: ${name}`);
  return name;
}

// Keep writes explicit. In-place mutations such as items.push(x) cannot tell
// the compiler which other expressions should be invalidated.
export function actions(code) {
  return js(code).map(statement => {
    const node = statement.expression;
    const target = node?.type === "AssignmentExpression" ? node.left
      : node?.type === "UpdateExpression" ? node.argument : null;
    if (target?.type !== "Identifier") throw new SyntaxError("onPress expects assignments to <let> variables");
    return { name: target.name, operator: node.operator, right: node.right };
  });
}

// Emit only the expression subset we can analyze. Property names and literals
// are not reads of similarly named state. resolve() records lexical captures.
export function emit(node, resolve) {
  const sub = child => emit(child, resolve);
  const args = list => list.map(sub).join(", ");
  switch (node.type) {
    case "Identifier": return resolve(node.name);
    case "Literal": return node.raw;
    case "ArrayExpression": return `[${args(node.elements)}]`;
    case "SpreadElement": return `...${sub(node.argument)}`;
    case "ObjectExpression": return `{${args(node.properties)}}`;
    case "Property":
      if (node.kind !== "init" || node.method) break;
      return `${node.computed ? `[${sub(node.key)}]` : node.key.name ?? node.key.raw}: ${sub(node.value)}`;
    case "MemberExpression":
      return `(${sub(node.object)})${node.computed ? `[${sub(node.property)}]` : `.${node.property.name}`}`;
    case "CallExpression":
      if (node.callee.type !== "MemberExpression" || node.callee.computed ||
          !["slice", "concat", "join", "includes", "at", "toUpperCase", "toLowerCase"].includes(node.callee.property.name)) break;
      return `${sub(node.callee)}(${args(node.arguments)})`;
    case "UnaryExpression":
      if (node.operator === "delete") break;
      return `(${node.operator} ${sub(node.argument)})`;
    case "BinaryExpression":
    case "LogicalExpression": return `(${sub(node.left)} ${node.operator} ${sub(node.right)})`;
    case "ConditionalExpression": return `(${sub(node.test)} ? ${sub(node.consequent)} : ${sub(node.alternate)})`;
    case "TemplateLiteral": return "`" + node.quasis.map((q, i) => q.value.raw +
      (q.tail ? "" : "${" + sub(node.expressions[i]) + "}")).join("") + "`";
  }
  throw new SyntaxError(`Unsupported expression: ${node.type}`);
}

export function parseTemplate(source) {
  const roots = [], stack = [];
  const parent = () => stack.at(-1);
  const read = range => parser.read(range);
  const unsupported = ({ start }) => { throw new SyntaxError(`Unsupported syntax at offset ${start}`); };
  let tag, attr;
  const parser = createParser({
    onError({ message, start }) { throw new SyntaxError(`${message} at offset ${start}`); },
    onOpenTagName(range) {
      tag = { name: read(range), attrs: Object.create(null), children: [] };
      (parent()?.children ?? roots).push(tag);
      if (tag.name === "let") return TagType.void;
    },
    onTagVar(range) {
      if (tag.name !== "let") unsupported(range);
      tag.variable = identifier(read(range.value));
    },
    onTagParams(range) {
      if (tag.name !== "for") unsupported(range);
      tag.params = read(range.value).split(",").map(s => identifier(s.trim()));
      if (tag.params.length > 2 || tag.params[0] === tag.params[1]) unsupported(range);
    },
    onTagArgs(range) {
      if (tag.name !== "if") unsupported(range);
      tag.test = expression(read(range.value));
    },
    onAttrName(range) {
      attr = read(range);
      const allowed = { let: [""], for: ["of"], View: ["class", "onPress"], Text: ["class"], Button: ["title", "class", "onPress"] };
      if (!allowed[tag.name]?.includes(attr) || attr in tag.attrs) unsupported(range);
      tag.attrs[attr] = null;
    },
    onAttrValue(range) {
      if (range.bound || attr === "onPress") unsupported(range);
      tag.attrs[attr] = expression(read(range.value));
    },
    onAttrMethod(range) {
      if (attr !== "onPress" || range.async || read(range.params.value).trim()) unsupported(range);
      tag.attrs.onPress = actions(read(range.body.value));
    },
    onOpenTagEnd(range) {
      if (Object.values(tag.attrs).includes(null)) unsupported(range);
      if (!range.selfClosed && tag.name !== "let") stack.push(tag);
    },
    onCloseTagEnd() { stack.pop(); },
    onText(range) {
      if (parent()?.name === "Text") parent().children.push({ literal: read(range) });
      else if (read(range).trim()) throw new SyntaxError("Text belongs inside <Text>");
    },
    onPlaceholder(range) {
      if (parent()?.name !== "Text") unsupported(range);
      parent().children.push({ expr: expression(read(range.value)) });
    },
    onScriptlet: unsupported, onAttrSpread: unsupported, onTagShorthandClass: unsupported,
    onTagShorthandId: unsupported, onAttrArgs: unsupported,
  });
  parser.parse(source);
  return roots;
}
