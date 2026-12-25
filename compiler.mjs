import fs from "node:fs";
import { pathToFileURL } from "node:url";
import { emit, identifier, parseTemplate } from "./template.mjs";

const lines = body => body.map(line => `  ${line}`).join("\n");
const outer = distance => "scope" + "[0]".repeat(distance);
const ref = (depth, binding) => `${outer(depth - binding.depth)}[${binding.slot}]`;

export function compileMarko(source, name = "Counter") {
  identifier(name);
  const nodes = parseTemplate(source);
  const states = new Map(), functions = [], helpers = new Set();
  const fn = (name, args, body) => functions.push(`function ${name}(${args}) {\n${lines(body)}\n}`);
  let serial = 0;
  const init = [];
  while (nodes[0]?.name === "let") {
    const { variable, attrs } = nodes.shift();
    if (!variable || !attrs[""] || states.has(variable)) throw new SyntaxError("Expected unique <let/name=value>");
    const slot = states.size;
    const value = emit(attrs[""], key => {
      if (!states.has(key)) throw new SyntaxError(`Unknown initial value: ${key}`);
      return ref(0, states.get(key));
    });
    init.push(`scope[${slot}] = ${value}; // ${variable}`);
    states.set(variable, { slot, depth: 0 });
  }
  if (nodes.length !== 1 || !["View", "Text", "Button"].includes(nodes[0].name)) {
    throw new SyntaxError("Expected one host root after the <let> declarations");
  }

  // A block owns a fixed slot layout and a list of statically determined sinks.
  // Only external reads escape a child block; loop parameters are local to it.
  function block(children, env, depth, id) {
    let next = depth ? 3 : states.size;
    const mount = [], drops = [], writers = [], captures = new Set();
    const alloc = (size = 1) => { const slot = next; next += size; return slot; };
    function read(node, deps) {
      return emit(node, key => {
        const binding = env.get(key);
        if (!binding) throw new SyntaxError(`Unknown binding: ${key}`);
        deps?.add(binding);
        return ref(depth, binding);
      });
    }
    function sink(deps, line) {
      if (!deps.size) return mount.push(line);
      const writer = `write${serial++}`;
      fn(writer, "scope", [line]);
      mount.push(`${writer}(scope);`);
      writers.push({ writer, deps });
      for (const dep of deps) if (dep.depth < depth) captures.add(dep);
    }
    function onPress(host, statements) {
      mount.push(`prop(${host}, "onPress", () => {`);
      for (const { name, operator, right } of statements) {
        const binding = env.get(name);
        if (binding?.depth !== 0) throw new SyntaxError(`Not writable: ${name}`);
        const current = ref(depth, binding);
        const op = operator === "++" ? "+" : operator === "--" ? "-" : operator.slice(0, -1);
        const value = right ? read(right) : "1";
        const result = !op ? value : `${current} ${op} (${value})`;
        mount.push(`  set_${name}(${outer(depth)}, ${result});`);
      }
      mount.push("});");
    }
    function render(tag, parent, before = "undefined") {
      const { name, attrs, children } = tag;
      const direct = parent === "parent";
      if (name === "if" || name === "for") {
        const test = name === "if";
        if (test ? !tag.test : !tag.params || !attrs.of) throw new SyntaxError(`Invalid <${name}>`);
        const slot = alloc(3), childId = serial++;
        const local = new Map(env);
        tag.params?.forEach((key, i) => local.set(key, { slot: i + 1, depth: depth + 1 }));
        const deps = block(children, local, depth + 1, childId);
        const capturesOuter = deps.size > 0;
        const values = test ? `${read(tag.test, deps)} ? [true] : []` : read(attrs.of, deps);
        helpers.add("region");
        helpers.add("reconcile");
        mount.push(`region(scope, ${slot}, ${parent}, ${before});`);
        sink(deps, `reconcile(scope, ${slot}, ${values}, create${childId}, update${childId}, drop${childId}, ${capturesOuter});`);
        if (direct) drops.push(`for (const row of scope[${slot + 2}]) drop${childId}(row);`, `discard(scope[${slot + 1}]);`);
        return;
      }
      if (!["View", "Text", "Button"].includes(name)) throw new SyntaxError(`Unsupported tag: ${name}`);
      const slot = alloc(name === "Text" ? 3 : 1), host = `scope[${slot}]`;
      mount.push(`${host} = element("${name === "Text" ? "text" : "view"}");`);
      if (attrs.class) {
        const deps = new Set();
        const value = read(attrs.class, deps);
        sink(deps, `prop(${host}, "class", ${value});`);
      } else if (name === "Button") mount.push(`prop(${host}, "class", "rounded-lg bg-primary px-5 py-3");`);
      if (name === "Button" || attrs.onPress) mount.push(`prop(${host}, "role", "button");`);
      if (attrs.onPress) onPress(host, attrs.onPress);
      if (name === "Text") {
        const deps = new Set();
        const pieces = children.map(part => {
          if (part.expr) return `String(${read(part.expr, deps)})`;
          if (part.literal != null) return JSON.stringify(part.literal);
          throw new SyntaxError("Nested tags inside Text are not supported");
        });
        helpers.add("writeText");
        sink(deps, `writeText(scope, ${slot}, ${pieces.join(" + ") || '""'});`);
      } else if (name === "Button") {
        if (!attrs.title || children.length) throw new SyntaxError("Use <Button title=... />");
        render({ name: "Text", attrs: { class: { type: "Literal", raw: '"text-primary-foreground"' } }, children: [{ expr: attrs.title }] }, host);
      } else {
        for (const child of children) render(child, host);
      }
      if (parent) mount.push(`insert(${parent}, ${host}${direct ? ", before" : ""});`);
      if (direct) drops.push(`discard(${host});`);
      return host;
    }

    if (depth) {
      helpers.add("discard");
      for (const child of children) render(child, "parent", "before");
      fn(`create${id}`, "scope, parent, before", mount);
      fn(`update${id}`, "scope", writers.map(({ writer }) => `${writer}(scope);`));
      fn(`drop${id}`, "scope", [...drops, "scope.length = 0;"]);
      return captures;
    }
    const root = render(children[0]);
    for (const [key, binding] of states) {
      const target = ref(0, binding);
      const writes = writers.filter(({ deps }) => deps.has(binding));
      if (writes.length) helpers.add("queue");
      fn(`set_${key}`, "scope, value", [
        `if (Object.is(${target}, value)) return;`, `${target} = value;`,
        ...writes.map(({ writer }) => `queue(scope, ${writer});`),
      ]);
    }
    return `export function ${name}() {\n${lines([`const scope = new Array(${next});`, ...init, ...mount, `return ${root};`])}\n}`;
  }

  const component = block(nodes, states, 0);
  return [
    `// Generated by compiler.mjs from ${name}.marko.\nimport { mount } from "nsh";\nimport { element, prop, insert } from "nsh:rt";` +
      (helpers.size ? `\nimport { ${[...helpers].join(", ")} } from "./nsh-marko-rt.js";` : ""),
    ...functions, component, `mount(${name});\n`,
  ].join("\n\n");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  for (const [name, output] of [["Counter", "App.js"], ["ControlFlow", "ControlFlow.js"]]) {
    const source = fs.readFileSync(`${name}.marko`, "utf8");
    fs.writeFileSync(output, compileMarko(source, name));
    console.log(`${name}.marko -> ${output}`);
  }
}
