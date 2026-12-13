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
(assignment left: (instance_variable) @def.field.trim)
((call method: (identifier) @_m arguments: (argument_list (string (string_content) @import)))
  (#any-of? @_m "require" "load"))
((call method: (identifier) @_m arguments: (argument_list (string (string_content) @include)))
  (#eq? @_m "require_relative"))
; attr_reader :url defines url and reads @url: all three are one name
((call method: (identifier) @_m arguments: (argument_list (simple_symbol) @def.field.trim))
  (#any-of? @_m "attr_reader" "attr_writer" "attr_accessor"))
(instance_variable) @name.trim
[(identifier) (constant)] @name
(comment) @text.comment
(string_content) @text.string
