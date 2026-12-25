import { compileSync } from '@marko/compiler';
import * as translator from '@marko/runtime-tags/translator';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

export function parse(source, filename) {
  const { ast, meta } = compileSync(source, filename, {
    translator, output: 'source', ast: true, code: false, cache: new Map(),
  });
  if (meta.diagnostics?.length) {
    throw new SyntaxError(meta.diagnostics.map(d => d.label || d.message).join('\n'));
  }
  return ast.program.body;
}

function fail(node, message) {
  const loc = node?.loc?.start;
  throw new SyntaxError(`${loc ? `${loc.line}:${loc.column + 1}: ` : ''}${message} (${node?.type})`);
}

function identifier(node) {
  if (node?.type !== 'Identifier' || !/^[A-Za-z_$][\w$]*$/.test(node.name) || node.typeAnnotation || node.optional) {
    fail(node, 'expected a simple ASCII identifier');
  }
  return node.name;
}

function member(node, name) {
  return node.type === 'MemberExpression' && !node.computed && node.property.type === 'Identifier' && node.property.name === name;
}

const arithmetic = { '+': 'add', '-': 'sub', '*': 'mul' };
const operators = { ...arithmetic, '%': 'rem', '===': 'eq', '!==': 'ne', '<': 'lt', '<=': 'le', '>': 'gt', '>=': 'ge' };

// Inside a sum lambda the parameter shadows outer bindings: rewrite its
// reads to {local} so no later pass resolves them against the outer scope.
function localize(value, param) {
  if (Array.isArray(value)) return value.map(v => localize(v, param));
  if (value && typeof value === 'object') {
    if (Object.keys(value).length === 1 && value.read === param) return { local: param };
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, localize(v, param)]));
  }
  return value;
}

// Only closed syntax nodes cross the boundary; never emit JavaScript source strings.
function expr(node, version) {
  const sub = n => expr(n, version);
  switch (node.type) {
    case 'Identifier': return { read: identifier(node) };
    case 'NumericLiteral':
      if (Number.isInteger(node.value) && node.value >= 0 && node.value <= 0xffffffff) {
        return { number: node.value };
      }
      break;
    case 'BinaryExpression': {
      const op = (version === 4 ? operators : arithmetic)[node.operator];
      if (op) return { [op]: [sub(node.left), sub(node.right)] };
      break;
    }
  }
  if (version !== 4) fail(node, 'unsupported numeric expression');
  switch (node.type) {
    case 'BooleanLiteral': return { bool: node.value };
    case 'StringLiteral': return { string: node.value };
    case 'UnaryExpression':
      if (node.operator === '!') return { not: sub(node.argument) };
      if (node.operator === '-') return { sub: [{ number: 0 }, sub(node.argument)] };
      break;
    case 'ArrayExpression':
      return { array: node.elements.map(item => {
        if (!item) fail(node, 'array holes are not supported');
        return item.type === 'SpreadElement' ? { spread: sub(item.argument) } : sub(item);
      }) };
    case 'ObjectExpression':
      return { object: node.properties.map(p => {
        if (p.type === 'SpreadElement') return { spread: sub(p.argument) };
        if (p.type !== 'ObjectProperty' || p.computed) fail(p, 'expected a simple property');
        const key = p.key.type === 'Identifier' ? p.key.name : p.key.type === 'StringLiteral' ? p.key.value : null;
        if (typeof key !== 'string' || !/^[A-Za-z_$][\w$]*$/.test(key)) fail(p, 'unsupported object key');
        return { key, value: sub(p.value) };
      }) };
    case 'MemberExpression': {
      // input.x resolves at the call site, never against a binding; deeper
      // chains compose through recursion as member/input nests.
      if (node.object.type === 'Identifier' && node.object.name === 'input' && !node.computed) {
        return { input: [identifier(node.property)] };
      }
      if (member(node, 'length')) return { length: sub(node.object) };
      if (node.computed) return { index: [sub(node.object), sub(node.property)] };
      return { member: [sub(node.object), identifier(node.property)] };
    }
    case 'CallExpression': {
      if (member(node.callee, 'slice') && !node.typeParameters && !node.typeArguments && node.arguments.length === 2) {
        return { slice: [sub(node.callee.object), ...node.arguments.map(sub)] };
      }
      if (node.callee.type === 'Identifier' && node.callee.name === 'sum' &&
          !node.typeParameters && !node.typeArguments && node.arguments.length === 2) {
        const [array, fn] = node.arguments;
        // An expression body is any non-block expression; the recursion itself
        // rejects node types this language does not have.
        if (fn.type !== 'ArrowFunctionExpression' || fn.params.length !== 1 || fn.async ||
            fn.body.type === 'BlockStatement' || fn.typeParameters || fn.returnType) {
          fail(fn, 'expected item => expression');
        }
        const param = identifier(fn.params[0]);
        return { sum: [sub(array), param, localize(sub(fn.body), param)] };
      }
      break;
    }
  }
  fail(node, 'unsupported expression');
}

function action(statement, version) {
  const e = statement.type === 'ExpressionStatement' && statement.expression;
  if (e?.type === 'UpdateExpression' && e.operator === '++') {
    const target = identifier(e.argument);
    if (version === 4) return { target, value: { increment: target } };
    return { target, value: { add: [{ read: target }, { number: 1 }] } };
  }
  if (e?.type === 'AssignmentExpression' && e.operator === '=') {
    return { target: identifier(e.left), value: expr(e.right, version) };
  }
  fail(statement, 'expected a standalone increment or assignment');
}

function tagName(node, version) {
  const name = node.name?.value;
  if (node.type !== 'MarkoTag' || node.name.type !== 'StringLiteral' ||
      (node.arguments && !(version === 4 && name === 'if')) ||
      (node.body.params?.length && !(version === 4 && name === 'for')) ||
      node.typeArguments || node.body.typeParameters || node.attributeTags?.length) {
    fail(node, 'expected a simple static tag');
  }
  return name;
}

function attributes(tag, ...names) {
  const attrs = tag.attributes;
  if (attrs.length !== names.length || attrs.some(a => a.type !== 'MarkoAttribute' || a.bound || a.modifier || a.arguments) ||
      names.some(name => !attrs.some(a => a.name === name))) fail(tag, `expected only ${names.join(', ')}`);
  return names.map(name => attrs.find(a => a.name === name).value);
}

function inputField(node) {
  if (node.type === 'MemberExpression' && !node.computed && node.object.type === 'Identifier' &&
      node.object.name === 'input' && node.property.type === 'Identifier') return node.property.name;
}

function parts(body, ctx) {
  return body.map(part => {
    if (part.type === 'MarkoText') return { literal: part.value };
    if (part.type === 'MarkoPlaceholder' && part.escape) {
      const v = part.value;
      const field = ctx.imports && inputField(v);
      if (field && (ctx.version !== 4 || field !== 'length')) return { input: field };
      return { value: expr(v, ctx.version) };
    }
    fail(part, 'expected text or an escaped placeholder');
  });
}

function button(tag, ctx) {
  const { version } = ctx;
  const body = tag.body.body;
  const hasTitle = version === 4 && tag.attributes.some(a => a.name === 'title');
  const hasClass = version === 4 && tag.attributes.some(a => a.name === 'class');
  // attributes() pins the exact allowed set; values are then read back by name.
  const [fn] = attributes(tag, 'onPress', ...(hasTitle ? ['title'] : []), ...(hasClass ? ['class'] : []));
  const cls = hasClass ? tag.attributes.find(a => a.name === 'class').value : null;
  const label = hasTitle ? tag.attributes.find(a => a.name === 'title').value : null;
  if (fn.type !== 'FunctionExpression' || fn.id || fn.params.length || fn.async || fn.generator ||
      fn.body.directives?.length || fn.typeParameters || fn.returnType) fail(fn, 'expected onPress() { ... }');
  let title;
  if (hasTitle) {
    if (body.length) fail(tag, 'use title or button content, not both');
    title = [{ value: expr(label, version) }];
  } else if (version >= 3) {
    title = parts(body, ctx);
  } else {
    if (body.length !== 1 || body[0].type !== 'MarkoText' || !body[0].value.trim()) fail(tag, 'expected a static button label');
    title = body[0].value.trim();
  }
  if (hasClass && cls.type !== 'StringLiteral') fail(cls, 'expected a static class');
  return { button: { title, actions: fn.body.body.map(s => action(s, version)), ...(hasClass ? { class: cls.value } : {}) } };
}

function host(tag, ctx, root = false) {
  const { version, imports, dynamic } = ctx;
  const name = tagName(tag, version);
  const body = tag.body.body;
  if (tag.var) fail(tag, 'unsupported tag variable');
  if (version === 4 && (name === 'if' || name === 'for')) {
    if (root || !body.length) fail(tag, 'expected a nonempty region inside a host');
    const children = () => body.map(child => host(child, { ...ctx, dynamic: true }));
    if (name === 'if') {
      // Current Marko uses <if=test>; the teaching fixtures use <if(test)>.
      if (tag.arguments && (tag.arguments.length !== 1 || tag.attributes.length)) fail(tag, 'expected one condition');
      const [test] = tag.arguments ?? attributes(tag, 'value');
      return { if: { test: expr(test, version), body: children() } };
    }
    const params = tag.body.params.map(identifier);
    if (params.length < 1 || params.length > 2) fail(tag, 'expected item and optional index');
    const [source] = attributes(tag, 'of');
    return { for: { params, source: expr(source, version), body: children() } };
  }
  if (imports && /^[a-z][a-z0-9]*(-[a-z0-9]+)+$/.test(name)) {
    if (body.length) fail(tag, 'component content is not supported');
    if (version === 4 && tag.attributes[0]?.name === 'item') {
      // A dynamic input prop: the expression stays symbolic; Rust binds it
      // per row at the call site.
      if (!dynamic) fail(tag, 'an item prop requires a dynamic position');
      const [value] = attributes(tag, 'item');
      imports.add(name);
      return { instance: { tag: name, item: expr(value, version) } };
    }
    if (version === 3 || (version === 4 && tag.attributes[0]?.name === 'title')) {
      const [title] = attributes(tag, 'title');
      if (title.type !== 'StringLiteral') fail(title, 'expected a static title');
      // v4 keeps the boundary in dynamic regions too; Rust lowers per-instance state.
      if (dynamic && version < 4) fail(tag, 'component calls require a fixed lifetime');
      imports.add(name);
      return { instance: { tag: name, title: title.value } };
    }
    if (dynamic) fail(tag, 'forwarding calls require a fixed lifetime');
    const [arg] = attributes(tag, 'value');
    const field = inputField(arg);
    const value = field ? { input: field } : { read: identifier(arg) };
    imports.add(name);
    return { call: { tag: name, value } };
  }
  if (name === 'Button') return button(tag, ctx);
  if (name !== 'View' && name !== 'Text') fail(tag, `unsupported host <${name}>`);
  const node = name === 'View' ? { view: body.map(child => host(child, ctx)) } : { text: parts(body, ctx) };
  if (!tag.attributes.length) return node;
  if (version !== 4) fail(tag, 'unsupported host attributes');
  const [cls] = attributes(tag, 'class');
  if (cls.type !== 'StringLiteral') fail(cls, 'expected a static class');
  return { styled: { class: cls.value, host: node } };
}

export function normalize(nodes, imports = null, version = imports ? 2 : 1) {
  if (!nodes.length) throw new SyntaxError('expected a host root');
  const declarations = nodes.slice(0, -1).map(tag => {
    const kind = tagName(tag);
    if ((kind !== 'let' && kind !== 'const') || tag.body.body.length) fail(tag, 'expected let or const before the root');
    const [value] = attributes(tag, 'value');
    return { kind, name: identifier(tag.var), init: expr(value, version) };
  });
  return { version, declarations, root: host(nodes.at(-1), { imports, version, dynamic: false }, true) };
}

export function readTemplate(filename) {
  return parse(readFileSync(filename, 'utf8'), filename);
}

if (import.meta.main) {
  const body = readTemplate(resolve(process.argv[2] ?? `${import.meta.dirname}/App.marko`));
  if (process.argv.includes('--ast')) {
    // Exclude taglib objects and locations from the human-readable AST dump.
    const omit = new Set(['tagDef', 'extra', 'loc', 'start', 'end']);
    console.log(JSON.stringify(body, (key, value) => omit.has(key) ? undefined : value, 2));
  } else console.log(JSON.stringify(normalize(body), null, 2));
}
