export const $template = "<output> </output>";
export const $walks = /* next(1), get, out(1) */"D l";
export const $setup = $_ => {};
import { _text, _template } from "@marko/runtime-tags/debug/dom";
export const $input_value = ($scope, input_value) => _text($scope["#text/0"], input_value);
export const $input = ($scope, input) => $input_value($scope, input.value);
export default /*@__PURE__*/_template("experiments/03-props-forwarding/tags/leaf-value.marko", $template, $walks, 0, $input);
