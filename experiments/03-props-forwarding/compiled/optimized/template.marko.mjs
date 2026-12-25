export const $template = /*@__PURE__*/(_w0 => `<button>+1</button>${_w0}`)(_levelOne_template);
export const $walks =
/*@__PURE__*/
/* get, over(1), <level-one> */
(_w0 => ` b/${_w0}&`)(_levelOne_walks);
import { _on, _let, _script, _template } from "@marko/runtime-tags/dom";
import { $input_value as _levelOne_input_value, $template as _levelOne_template, $walks as _levelOne_walks } from "./tags/level-one.marko";
const $count = /*@__PURE__*/_let(2, $scope => _levelOne_input_value($scope.b, $scope.c));
const $setup__script = _script("AvpH6Tj", $scope => _on($scope.a, "click", function () {
  $count($scope, +$scope.c + 1);
}));
export function $setup($scope) {
  $count($scope, 0);
  $setup__script($scope);
}
export default /*@__PURE__*/_template("zBmnSAQ", $template, $walks, $setup);
