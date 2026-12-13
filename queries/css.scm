(class_selector (class_name) @def.selector)
(id_selector (id_name) @def.selector)
((declaration (property_name) @def.variable) (#match? @def.variable "^--"))
((call_expression (function_name) @_f (arguments (plain_value) @name)) (#eq? @_f "var"))
(import_statement (string_value) @include)
(import_statement (call_expression (arguments (string_value) @include)))
(comment) @text.comment
(string_value) @text.string
