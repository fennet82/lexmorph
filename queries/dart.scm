(class_declaration name: (identifier) @def.type)
(enum_declaration name: (identifier) @def.type)
(function_signature name: (identifier) @def.function)
(formal_parameter name: (identifier) @def.parameter)
(initialized_identifier name: (identifier) @def.variable)
(import_or_export) @import
[(identifier) (type_identifier)] @name
(comment) @text.comment
(string_literal) @text.string
