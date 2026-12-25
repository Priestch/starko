import { _let, _on, _script, _template, _text } from "@marko/runtime-tags/dom";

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