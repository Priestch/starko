export const $template = _levelThree_template;
export const $walks =
/*@__PURE__*/
/* <level-three> */
(_w0 => `/${_w0}&`)(_levelThree_walks);
export const $setup = $_ => {};
import { $input_value as _levelThree_input_value, $template as _levelThree_template, $walks as _levelThree_walks } from "./level-three.marko";
export const $input_value = ($scope, input_value) => _levelThree_input_value($scope["#childScope/0"], input_value);
export const $input = ($scope, input) => $input_value($scope, input.value);
import { _template } from "@marko/runtime-tags/debug/dom";
export default /*@__PURE__*/_template("experiments/03-props-forwarding/tags/level-two.marko", $template, $walks, 0, $input);
