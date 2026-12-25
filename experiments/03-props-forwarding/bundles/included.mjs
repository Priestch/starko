//#region node_modules/@marko/runtime-tags/dist/dom-BVMF-DTl.mjs
let decodeAccessor = (num) => (num + (num < 26 ? 10 : num < 962 ? 334 : 11998)).toString(36);
let branchesEnabled;
let rendering;
let runId = 2;
let pendingEffects = [];
let pendingRenders = [];
let queuePendingRender = (render) => {
	let i = pendingRenders.length;
	for (; i;) {
		let parentIndex = i - 1 >> 1, parent = pendingRenders[parentIndex];
		if (render.a - parent.a >= 0) break;
		pendingRenders[i] = parent, i = parentIndex;
	}
	pendingRenders[i] = render;
};
let runEffects = (effects) => {
	for (let i = 0; i < effects.length;) effects[i++](effects[i++]);
};
let runRender = (render) => {
	branchesEnabled && render.b.F?.H === 0 || render.c(render.b, render.d);
};
let catchEnabled;
let abortsEnabled;
let subscriptionsEnabled;
let delegate = (type, handler) => handler[1 + type] ||= (document.addEventListener(type, handler, !0), 1 + type);
let parsers = {};
let nextScopeId = 1e6;
let collectingScopes;
let isScheduled;
let channel;
let _var_change = (scope, value) => scope.U?.(value);
let currentNode;
let walkNextSibling = (_) => currentNode = currentNode.nextSibling || currentNode;
let _resumed = {};
function queueRender(scope, signal, signalKey, value, scopeKey = scope.L) {
	let render;
	if (signalKey >= 0 && (render = scope[signalKey])) {
		if (render.d = value, render.e === runId || catchEnabled && render.f) return;
		render.e = runId;
	} else render = {
		a: scopeKey * 1e6 + signalKey,
		b: scope,
		c: signal,
		d: value,
		e: runId
	}, signalKey >= 0 && (scope[signalKey] = render);
	queuePendingRender(render);
}
function queueEffect(scope, fn) {
	pendingEffects.push(fn, scope);
}
function run() {
	let effects = pendingEffects;
	try {
		rendering = 1, runRenders();
	} finally {
		runId++, rendering = 0, pendingRenders = [], pendingEffects = [];
	}
	runEffects(effects);
}
function prepareEffects(fn) {
	let prevRenders = pendingRenders, prevEffects = pendingEffects, preparedEffects = pendingEffects = [];
	pendingRenders = [];
	try {
		rendering = 1, fn(), runRenders();
	} finally {
		runId++, rendering = 0, pendingRenders = prevRenders, pendingEffects = prevEffects;
	}
	return preparedEffects;
}
function runRenders(renders = pendingRenders) {
	for (; renders.length;) {
		let render = renders[0], item = renders.pop(), length = renders.length;
		if (length) {
			let i = 0, child;
			for (; (child = i * 2 + 1) < length && (child + 1 < length && renders[child + 1].a - renders[child].a < 0 && child++, !(renders[child].a - item.a >= 0));) renders[i] = renders[child], i = child;
			renders[i] = item;
		}
		runRender(render);
	}
}
function $signalReset(scope, id) {
	let ctrl = scope.A?.[id];
	ctrl && (scope.A[id] = void 0, rendering ? queueEffect(ctrl, abort) : abort(ctrl));
}
function abort(ctrl) {
	ctrl.abort();
}
function _on(element, type, handler) {
	element[delegate(type, handleDelegated)] = handler || null;
}
function handleDelegated(ev) {
	let target = !rendering && ev.target;
	for (; target;) target[1 + ev.type]?.(ev, target), target = ev.bubbles && !ev.cancelBubble && target.parentNode;
}
function parseHTML(html, ns) {
	let parser = parsers[ns] ||= document.createElementNS(ns, "template");
	return parser.innerHTML = html, parser.content || parser;
}
function createScope($global, closestBranch) {
	let scope = {
		L: nextScopeId++,
		H: runId,
		F: closestBranch,
		$: $global
	};
	return collectingScopes?.push(scope), scope;
}
function skipScope() {
	return nextScopeId++;
}
function destroyBranch(branch) {
	branch.N?.D.delete(branch), destroyNestedScopes(branch);
}
function destroyNestedScopes(scope) {
	let counter = catchEnabled && scope.O;
	counter?.m ? counter.m = 0 : counter && (counter.i = 0), scope.H = 0, scope.D?.forEach(destroyNestedScopes), scope.B?.forEach(cleanupScope);
}
function cleanupScope(scope) {
	if (subscriptionsEnabled && scope.Z?.forEach(unsubscribe, scope), abortsEnabled) for (let id in scope.A) $signalReset(scope, id);
}
function unsubscribe(subscribers) {
	subscribers.delete(this);
}
function removeAndDestroyBranch(branch) {
	destroyBranch(branch), removeChildNodes(branch.S, branch.K);
}
function insertBranchBefore(branch, parentNode, nextSibling) {
	parentNode.insertBefore(branch.S.parentNode || branch.S, nextSibling);
}
function flush() {
	--isScheduled && requestAnimationFrame(triggerMacroTask), run();
}
function triggerMacroTask() {
	channel || (channel = new MessageChannel(), channel.port1.onmessage = flush), channel.port2.postMessage(0);
}
function _let(id, fn) {
	let valueAccessor = decodeAccessor(id);
	return (scope, value) => (rendering ? scope.H === runId && (scope[valueAccessor] = value, fn?.(scope)) : (scope[valueAccessor] !== value || !(valueAccessor in scope)) && (scope[valueAccessor] = value, fn) && (isScheduled || (isScheduled = 2, queueMicrotask(flush)), queueRender(scope, fn, id)), value);
}
function _script(id, fn) {
	return _resumed[id] = fn, (scope) => queueEffect(scope, fn);
}
/** Cloned templates are small, where a TreeWalker's per-step cost dominates. */
function walk(startNode, walkCodes, branch) {
	currentNode = startNode, currentNode = walkInternal(0, walkCodes, branch);
}
function walkInternal(currentWalkIndex, walkCodes, scope) {
	let value, currentMultiplier, storedMultiplier = 0, currentScopeIndex = 0;
	for (; currentWalkIndex < walkCodes.length;) if (value = walkCodes.charCodeAt(currentWalkIndex++), currentMultiplier = storedMultiplier, storedMultiplier = 0, value === 32) scope[decodeAccessor(currentScopeIndex++)] = currentNode;
	else if (value === 37 || value === 49) currentNode.replaceWith(currentNode = scope[decodeAccessor(currentScopeIndex++)] = new Text()), value === 49 && (scope[decodeAccessor(currentScopeIndex++)] = skipScope());
	else if (value === 38) return currentWalkIndex;
	else if (value === 47 || value === 48) currentWalkIndex = walkInternal(currentWalkIndex, walkCodes, scope[decodeAccessor(currentScopeIndex++)] = createScope(scope.$, scope.F)), value === 48 && (scope[decodeAccessor(currentScopeIndex++)] = skipScope());
	else if (value < 92) for (value = 25 * currentMultiplier + value - 67; value--;) if (currentNode.firstChild) currentNode = currentNode.firstChild;
	else {
		for (; !currentNode.nextSibling && currentNode.parentNode;) currentNode = currentNode.parentNode;
		walkNextSibling();
	}
	else if (value < 107) for (value = 10 * currentMultiplier + value - 97; value--;) walkNextSibling();
	else if (value < 117) {
		for (value = 10 * currentMultiplier + value - 107; value--;) currentNode = currentNode.parentNode || currentNode;
		walkNextSibling();
	} else storedMultiplier = currentMultiplier * 10 + value - 117;
}
function createBranch($global, renderer, parentScope, parentNode) {
	let branch = createScope($global);
	return branch._ = renderer.e || parentScope, setParentBranch(branch, parentScope?.F), renderer.b?.(branch, parentNode.namespaceURI), branch;
}
function setParentBranch(branch, parentBranch) {
	parentBranch && (branch.N = parentBranch, (parentBranch.D ||= /* @__PURE__ */ new Set()).add(branch)), branch.F = branch;
}
function _content(id, template, walks, setup, params, dynamicScopesAccessor) {
	walks = walks ? walks.replace(/[^\0-1]+$/, "") : "", setup = setup ? setup._ || setup : void 0, params ||= void 0;
	let cloneables = {}, clone = template ? (branch, ns) => (cloneables[ns] ||= createCloneableHTML(template, walks, ns))(branch) : (branch) => walk(branch.S = branch.K = new Text(), walks, branch);
	return _resumed[id] = (owner) => ({
		a: id,
		b: clone,
		e: owner,
		c: setup,
		d: params,
		f: dynamicScopesAccessor
	});
}
function createCloneableHTML(html, walks, ns) {
	let { firstChild, lastChild } = parseHTML(html, ns), parent = new DocumentFragment();
	return insertChildNodes(parent, null, firstChild, lastChild), firstChild === lastChild && firstChild.nodeType < 8 ? (branch) => walk(branch.S = branch.K = firstChild.cloneNode(!0), walks, branch) : (branch) => {
		let clone = parent.cloneNode(!0);
		clone.namespaceURI = ns, walk(clone.firstChild, walks, branch), branch.S = clone.firstChild, branch.K = clone.lastChild;
	};
}
function _to_text(value) {
	return value || value === 0 ? value + "" : "";
}
function _text(node, value) {
	let normalizedValue = _to_text(value);
	node.data !== normalizedValue && (node.data = normalizedValue);
}
function removeChildNodes(startNode, endNode) {
	for (endNode = endNode.nextSibling; startNode !== endNode;) {
		let next = startNode.nextSibling;
		startNode.remove(), startNode = next;
	}
}
function insertChildNodes(parentNode, referenceNode, startNode, endNode) {
	for (endNode = endNode.nextSibling; startNode !== endNode;) {
		let next = startNode.nextSibling;
		parentNode.insertBefore(startNode, referenceNode), startNode = next;
	}
}

//#endregion
//#region node_modules/@marko/runtime-tags/dist/dom.mjs
let _template = (id, template, walks, setup, inputSignal) => {
	let renderer = _content(id, template, walks, setup, inputSignal)();
	return renderer.mount = mount, renderer._ = renderer, _resumed[id] = renderer;
};
function mount(input = {}, reference, position) {
	let branch, parentNode = reference, nextSibling = null, { $global } = input;
	switch ($global ? ({$global, ...input} = input, $global = {
		runtimeId: "M",
		renderId: "_",
		...$global
	}) : $global = {
		runtimeId: "M",
		renderId: "_"
	}, position) {
		case "beforebegin":
			parentNode = reference.parentNode, nextSibling = reference;
			break;
		case "afterbegin":
			nextSibling = reference.firstChild;
			break;
		case "afterend": parentNode = reference.parentNode, nextSibling = reference.nextSibling;
	}
	let curValue, args = this.d, effects = prepareEffects((_) => {
		branch = createBranch($global, this, void 0, parentNode), branch.T = (newValue) => curValue = newValue, this.c?.(branch), args?.(branch, input);
	});
	return insertBranchBefore(branch, parentNode, nextSibling), runEffects(effects), {
		get value() {
			return curValue;
		},
		set value(newValue) {
			_var_change(branch, newValue);
		},
		update(newInput = {}) {
			args && (newInput.$global && ({$global, ...newInput} = newInput), runEffects(prepareEffects((_) => args(branch, newInput))));
		},
		destroy() {
			removeAndDestroyBranch(branch);
		}
	};
}

//#endregion
//#region compiled/optimized/tags/leaf-value.marko.mjs
const $template$5 = "<output> </output>";
const $input_value$4 = ($scope, input_value) => _text($scope.a, input_value);

//#endregion
//#region compiled/optimized/tags/level-four.marko.mjs
const $template$4 = $template$5;
const $walks$4 = /*@__PURE__*/ ((_w0) => `/${_w0}&`)("D l");
const $input_value$3 = ($scope, input_value) => $input_value$4($scope.a, input_value);

//#endregion
//#region compiled/optimized/tags/level-three.marko.mjs
const $template$3 = $template$4;
const $walks$3 = /*@__PURE__*/ ((_w0) => `/${_w0}&`)($walks$4);
const $input_value$2 = ($scope, input_value) => $input_value$3($scope.a, input_value);

//#endregion
//#region compiled/optimized/tags/level-two.marko.mjs
const $template$2 = $template$3;
const $walks$2 = /*@__PURE__*/ ((_w0) => `/${_w0}&`)($walks$3);
const $input_value$1 = ($scope, input_value) => $input_value$2($scope.a, input_value);

//#endregion
//#region compiled/optimized/tags/level-one.marko.mjs
const $template$1 = $template$2;
const $walks$1 = /*@__PURE__*/ ((_w0) => `/${_w0}&`)($walks$2);
const $input_value = ($scope, input_value) => $input_value$1($scope.a, input_value);

//#endregion
//#region compiled/optimized/template.marko.mjs
const $template = /*@__PURE__*/ ((_w0) => `<button>+1</button>${_w0}`)($template$1);
const $walks = /*@__PURE__*/ ((_w0) => ` b/${_w0}&`)($walks$1);
const $count = /*@__PURE__*/ _let(2, ($scope) => $input_value($scope.b, $scope.c));
const $setup__script = _script("AvpH6Tj", ($scope) => _on($scope.a, "click", function() {
	$count($scope, +$scope.c + 1);
}));
function $setup($scope) {
	$count($scope, 0);
	$setup__script($scope);
}
var template_marko_default = /*@__PURE__*/ _template("zBmnSAQ", $template, $walks, $setup);

//#endregion
export { $setup, $template, $walks, template_marko_default as default };