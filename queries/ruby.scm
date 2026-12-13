(class name: (constant) @def.type)
(module name: (constant) @def.type)
(method name: (identifier) @def.function)
(singleton_method name: (identifier) @def.function)
(method_parameters (identifier) @def.parameter)
(optional_parameter name: (identifier) @def.parameter)
(keyword_parameter name: (identifier) @def.parameter)
(block_parameters (identifier) @def.parameter)
(assignment left: (identifier) @def.variable)
(assignment left: (constant) @def.variable)
(assignment left: (instance_variable) @def.field)
((call method: (identifier) @_m arguments: (argument_list (string (string_content) @import)))
  (#any-of? @_m "require" "require_relative" "load"))
[(identifier) (constant) (instance_variable)] @name
(comment) @text.comment
(string_content) @text.string
