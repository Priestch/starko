export const $template = _levelFour_template;
export const $walks =
/*@__PURE__*/
/* <level-four> */
(_w0 => `/${_w0}&`)(_levelFour_walks);
export const $setup = $_ => {};
import { $input_value as _levelFour_input_value, $template as _levelFour_template, $walks as _levelFour_walks } from "./level-four.marko";
export const $input_value = ($scope, input_value) => _levelFour_input_value($scope["#childScope/0"], input_value);
export const $input = ($scope, input) => $input_value($scope, input.value);
import { _template } from "@marko/runtime-tags/debug/dom";
export default /*@__PURE__*/_template("experiments/03-props-forwarding/tags/level-three.marko", $template, $walks, 0, $input);
