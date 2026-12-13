(class_selector (class_name) @def.selector)
(id_selector (id_name) @def.selector)
((declaration (property_name) @def.variable) (#match? @def.variable "^(--|[$])"))
(variable) @name
((call_expression (function_name) @_f (arguments (plain_value) @name)) (#eq? @_f "var"))
(mixin_statement name: (identifier) @def.function)
(include_statement (identifier) @name)
(use_statement (string_value) @import)
(import_statement (string_value) @include)
(import_statement (call_expression (arguments (string_value) @include)))
(comment) @text.comment
(js_comment) @text.comment
(string_value) @text.string
