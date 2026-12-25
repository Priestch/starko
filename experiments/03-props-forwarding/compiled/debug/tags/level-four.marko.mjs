export const $template = _leafValue_template;
export const $walks =
/*@__PURE__*/
/* <leaf-value> */
(_w0 => `/${_w0}&`)(_leafValue_walks);
export const $setup = $_ => {};
import { $input_value as _leafValue_input_value, $template as _leafValue_template, $walks as _leafValue_walks } from "./leaf-value.marko";
export const $input_value = ($scope, input_value) => _leafValue_input_value($scope["#childScope/0"], input_value);
export const $input = ($scope, input) => $input_value($scope, input.value);
import { _template } from "@marko/runtime-tags/debug/dom";
export default /*@__PURE__*/_template("experiments/03-props-forwarding/tags/level-four.marko", $template, $walks, 0, $input);
