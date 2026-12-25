export const $template = "<output> </output>";
export const $walks = /* next(1), get, out(1) */"D l";
export const $setup = $_ => {};
import { _text, _template } from "@marko/runtime-tags/dom";
export const $input_value = ($scope, input_value) => _text($scope.a, input_value);
export const $input = ($scope, input) => $input_value($scope, input.value);
export default /*@__PURE__*/_template("S9i1elS", $template, $walks, 0, $input);
