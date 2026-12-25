export const $template = _levelTwo_template;
export const $walks =
/*@__PURE__*/
/* <level-two> */
(_w0 => `/${_w0}&`)(_levelTwo_walks);
export const $setup = $_ => {};
import { $input_value as _levelTwo_input_value, $template as _levelTwo_template, $walks as _levelTwo_walks } from "./level-two.marko";
export const $input_value = ($scope, input_value) => _levelTwo_input_value($scope["#childScope/0"], input_value);
export const $input = ($scope, input) => $input_value($scope, input.value);
import { _template } from "@marko/runtime-tags/debug/dom";
export default /*@__PURE__*/_template("experiments/03-props-forwarding/tags/level-one.marko", $template, $walks, 0, $input);
